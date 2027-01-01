//! Compile a single selected source and publish a verified page.
#![feature(rustc_private)]
#![cfg_attr(windows, feature(windows_by_handle))]
// Stable iteration order is part of the output contract (#211).
#![deny(clippy::disallowed_methods, clippy::iter_over_hash_type)]
extern crate rustc_abi;
extern crate rustc_ast;
extern crate rustc_borrowck;
extern crate rustc_driver;
extern crate rustc_hir;
extern crate rustc_interface;
extern crate rustc_lexer;
extern crate rustc_lint;
extern crate rustc_middle;
extern crate rustc_mir_dataflow;
extern crate rustc_mir_transform;
extern crate rustc_parse;
extern crate rustc_session;
extern crate rustc_span;

use clap::Parser;
use rustc_plugin::{CrateFilter, RustcPlugin, RustcPluginArgs, Utf8Path};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, env};

mod steps;
pub use steps::selection::cli;

#[derive(Default)]
pub struct RVPlugin<'a> {
    stage: Option<&'a std::cell::OnceCell<steps::selection::Request>>,
}

#[derive(Parser, Serialize, Deserialize, Debug)]
pub struct RVPluginArgs {
    /// Save vis_code.svg and vis_timeline.svg beside the selected source.
    #[arg(short, long)]
    write_to_cwd: bool,
    /// Select a source in this crate. Defaults to the crate root.
    #[arg(short, long)]
    file: Option<String>,
    /// Inspect an earlier stage of the moves lesson, or its final page.
    #[arg(long, value_enum, conflicts_with = "write_to_cwd")]
    #[serde(default)]
    lesson: Option<steps::Trace>,
    /// Select the target of a standalone example. Cargo projects
    /// continue to use their actual library and binary targets.
    #[arg(long, hide = true, conflicts_with = "file")]
    #[serde(default)]
    snippet: bool,
    /// Maximum length of one complete reply, including the final LF.
    #[arg(long, hide = true, conflicts_with = "write_to_cwd")]
    #[serde(default)]
    page_bytes: Option<usize>,
    #[arg(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stage: Option<std::path::PathBuf>,
}

impl RustcPlugin for RVPlugin<'_> {
    type Args = RVPluginArgs;

    fn version(&self) -> Cow<'static, str> {
        env!("CARGO_PKG_VERSION").into()
    }

    fn driver_name(&self) -> Cow<'static, str> {
        "rv-plugin-driver".into()
    }

    fn args(&self, _target_dir: &Utf8Path) -> RustcPluginArgs<Self::Args> {
        let mut args = RVPluginArgs::parse_from(env::args().skip(1));
        if env::var_os("RV3_FACTS").is_some_and(|v| v != "0" && !v.is_empty()) {
            eprintln!("rustviz: the old RV3_FACTS schema is retired. Use --lesson checked for the moves history.");
        }
        if let Some(cell) = self.stage {
            if let Err(e) = steps::selection::prepare(&mut args, cell) {
                clap::Error::raw(clap::error::ErrorKind::Io, format!("rustviz: {e}\n")).exit();
            }
        }
        RustcPluginArgs {
            args,
            filter: CrateFilter::OnlyWorkspace,
        }
    }

    fn run(
        self,
        mut compiler_args: Vec<String>,
        args: Self::Args,
    ) -> rustc_interface::interface::Result<()> {
        compiler_args
            .extend(["-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned));
        let mut callbacks = RVCallbacks {
            args,
            library: false,
            reads: Default::default(),
        };
        rustc_driver::run_compiler(&compiler_args, &mut callbacks);
        if callbacks.library {
            rustc_driver::run_compiler(&compiler_args, &mut callbacks);
        }
        Ok(())
    }
}

struct RVCallbacks {
    args: RVPluginArgs,
    library: bool,
    reads: steps::inputs::Reads,
}

impl rustc_driver::Callbacks for RVCallbacks {
    fn config(&mut self, config: &mut rustc_interface::Config) {
        if self.args.snippet {
            use rustc_session::config::CrateType;
            // The generated package has one metadata-only target.
            // Resolution only looks up main for an executable.
            config.opts.crate_types = vec![if self.library {
                CrateType::Rlib
            } else {
                CrateType::Executable
            }];
            config.opts.incremental = None;
        }
        self.reads = steps::inputs::Reads::observe(config);
        config.override_queries = Some(steps::facts::override_queries);
        if self.args.stage.is_some() {
            steps::selection::track(config);
        }
    }

    fn after_expansion<'tcx>(
        &mut self,
        _compiler: &rustc_interface::interface::Compiler,
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        // Decide once, before checking any entry signature. Use
        // rustc's root value namespace after cfg, imports and macros.
        // An ill-typed main must fail as a program. Only the absence
        // of an entry selects a fresh library compilation.
        if self.args.snippet
            && !self.library
            && tcx
                .resolutions(())
                .main_def
                .and_then(|d| d.opt_fn_def_id())
                .is_none()
            && !rustc_hir::find_attr!(tcx, crate, NoMain)
            && !tcx
                .hir_free_items()
                .any(|item| rustc_hir::find_attr!(tcx.hir_attrs(item.hir_id()), RustcMain))
        {
            self.library = true;
            return rustc_driver::Compilation::Stop;
        }
        rustc_driver::Compilation::Continue
    }

    fn after_analysis<'tcx>(
        &mut self,
        _compiler: &rustc_interface::interface::Compiler,
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
    ) -> rustc_driver::Compilation {
        let trace = self.args.lesson.unwrap_or(steps::Trace::Page);
        match catch_plugin_panic(|| steps::emit(tcx, &self.args, trace, &self.reads)) {
            Ok(()) => rustc_driver::Compilation::Continue,
            Err(msg) => {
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
    if msg.starts_with("called `Option::unwrap()`") || msg.starts_with("called `Result::unwrap()`")
    {
        return "an internal lookup found nothing where RustViz expected something".to_string();
    }
    msg.to_string()
}

// The hook supplies locations for both local and fatal panics.
// Take each report on the unwinding thread. A second panic must
// never be attributed to the first.
thread_local! {
    static LAST_PANIC: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn location(at: &std::panic::Location<'_>) -> String {
    let path = at.file().replace('\\', "/");
    let file = path.rsplit_once("/src/").map_or(path.as_str(), |(_, s)| s);
    format!("{file}:{}", at.line())
}

fn panic_detail(payload: &(dyn std::any::Any + Send)) -> String {
    let detail = LAST_PANIC.take().unwrap_or_else(|| {
        payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_else(|| "unknown panic".to_string())
    });
    one_line(&detail)
}

// rustviz-lib reads the prefix line by line.
fn one_line(detail: &str) -> String {
    let detail: String = detail.split_whitespace().collect::<Vec<_>>().join(" ");
    match detail.char_indices().nth(300) {
        Some((i, _)) => format!("{}...", &detail[..i]),
        None => detail,
    }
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
        let loc = info.location().map(location);
        let msg = friendly_reason(&msg);
        LAST_PANIC.set(Some(match loc {
            Some(loc) => format!("{}: {}", loc, msg),
            None => msg,
        }));
        if verbose {
            prev_in_hook(info);
        }
    }));

    let result = panic::catch_unwind(panic::AssertUnwindSafe(f));
    panic::set_hook(Box::new(move |info| prev(info)));

    result.map_err(|payload| {
        let detail = panic_detail(&*payload);
        format!(
            "{}RustViz can't visualize this program yet (internal error at {}). \
       Please report it at {} with your snippet.",
            UNSUPPORTED_PREFIX, detail, ISSUES_URL
        )
    })
}

// Exercise the panic path without keeping a valid Rust program broken.
// The hook belongs to the process, so run it in an isolated test child.
#[test]
fn panic_produces_one_readable_line() {
    const CHILD: &str = "RV_TEST_PANIC_CHILD";
    if env::var_os(CHILD).is_some() {
        let message =
            catch_plugin_panic(|| panic!("internal state: missing\nsource line")).unwrap_err();
        eprintln!("{message}");
        assert_eq!(
            friendly_reason("called `Option::unwrap()` on a `None` value"),
            "an internal lookup found nothing where RustViz expected something"
        );
        return;
    }
    let output = std::process::Command::new(env::current_exe().unwrap())
        .args(["--exact", "panic_produces_one_readable_line", "--nocapture"])
        .env(CHILD, "1")
        .env("RUST_BACKTRACE", "0")
        .env_remove("RUSTVIZ_DEBUG")
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{stderr}");
    let line = stderr.trim_end();
    assert_eq!(line.lines().count(), 1, "{stderr}");
    let rest = line
        .strip_prefix(UNSUPPORTED_PREFIX)
        .unwrap()
        .strip_prefix("RustViz can't visualize this program yet (internal error at lib.rs:")
        .unwrap();
    let (location, reason) = rest.split_once(": ").unwrap();
    assert!(location.parse::<u32>().unwrap() > 0);
    assert_eq!(reason, "missing source line). Please report it at https://github.com/rustviz/rustviz/issues with your snippet.");
}
