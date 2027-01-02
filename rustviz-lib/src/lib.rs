//! Public interface to the RustViz rustc plugin.
//!
//! [`Rustviz::new`] runs the plugin against a single-file crate built
//! from `code` and returns the rendered code-panel and timeline-panel SVGs.
//!
//! # Example
//!
//! ```no_run
//! use rustviz_lib::Rustviz;
//!
//! let code = r#"
//! fn main() {
//!     let s = String::from("hello");
//!     let t = s;
//!     let _last = t;
//! }
//! "#;
//!
//! let rv = Rustviz::new(code).expect("plugin invocation failed");
//! for note in rv.notes() { eprintln!("{note}"); }
//! std::fs::write("code.svg", rv.code_panel_string()).unwrap();
//! std::fs::write("timeline.svg", rv.timeline_panel_string()).unwrap();
//! ```
//!
//! # Execution backends
//!
//! There are three backends, selected by the `RV_RUNNER` env var:
//!
//! - `RV_RUNNER=local` (default) shells out to `cargo rv-plugin` against
//!   a generated tempdir crate. Fast, no Docker dependency. **Not safe for
//!   untrusted input** — proc-macro expansion in user code is arbitrary
//!   code execution. Right choice for library callers, the CLI, mdbook
//!   builds, and any other context where the input is trusted.
//! - `RV_RUNNER=sandbox` runs `playground/runner/rv-runner.sh` under the
//!   per-request sandbox launcher named by `RV_SANDBOX_CMD` (on Cloud Run,
//!   its built-in `sandbox do`). Used by the Cloud Run playground image,
//!   which bundles the toolchain, plugin and runner script.
//! - `RV_RUNNER=docker` runs the plugin inside the
//!   `rustviz/rustviz-runner` image with no network, a read-only
//!   filesystem, tmpfs-backed `/work`, and capped memory / CPU / pids /
//!   wall-time. The only backend appropriate for untrusted input; the
//!   playground server explicitly opts into it. See
//!   `playground/SECURITY.md` for the full sandboxing contract.
//!
//! The default is `local`, since library use is the common case.

use std::{
    env,
    error::Error,
    fmt, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tempfile::{tempdir, TempDir};

#[cfg(windows)]
mod runner_windows;

/// Verbatim contents of `rust-toolchain.toml`, embedded at compile
/// time. The single source of truth for which nightly + components
/// RustViz needs — rustup's auto-install (via the
/// workspace-root copy), the local-runner backend below (writes it
/// into the per-request temp crate), and `rustviz init` (parses it
/// for the rustup install command) all derive from this one constant.
///
/// The file ships in two locations: the workspace root (where rustup
/// reads it for `cargo` invocations against the workspace) and inside
/// this crate (so `cargo publish` can include it in the published
/// tarball — `include_str!` paths can't reach above the crate root).
/// `scripts/bump-nightly.sh` keeps the two in sync, and a unit test
/// below asserts they match when both exist.
pub const TOOLCHAIN: &str = include_str!("../rust-toolchain.toml");

/// Channel string from `rust-toolchain.toml` — e.g. `"nightly-2026-05-01"`.
/// Used by `rustviz init` to pin the `+toolchain` selector when
/// invoking `cargo install` against the plugin.
pub fn toolchain_channel() -> &'static str {
    parse_toolchain_field("channel")
        .and_then(|v| trim_quotes(v))
        .expect("rust-toolchain.toml is missing a `channel = \"…\"` line")
}

/// Components from `rust-toolchain.toml`, e.g.
/// `["rust-src", "rustc-dev", "llvm-tools-preview"]`. Used by
/// `rustviz init` for the `--component` flag of `rustup toolchain
/// install`.
pub fn toolchain_components() -> Vec<&'static str> {
    let raw = parse_toolchain_field("components")
        .expect("rust-toolchain.toml is missing a `components = […]` line");
    let inside = raw.trim().trim_start_matches('[').trim_end_matches(']');
    inside
        .split(',')
        .map(str::trim)
        .filter_map(trim_quotes)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Tiny, format-specific parser. We don't want a full TOML
/// dependency just for two fields — `rust-toolchain.toml` is
/// hand-edited and stable in shape, so a line scan is plenty.
/// Returns the slice after the first `=` on a `key = …` line at
/// any indentation, or `None` if no such line exists.
fn parse_toolchain_field(key: &str) -> Option<&'static str> {
    for line in TOOLCHAIN.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix(key) {
            // Allow `key=` and `key =` (any whitespace).
            let after_key = rest.trim_start();
            if let Some(eq_rest) = after_key.strip_prefix('=') {
                return Some(eq_rest.trim());
            }
        }
    }
    None
}

fn trim_quotes(s: &str) -> Option<&str> {
    let s = s.trim();
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
}

/// Display a plain [`Rustviz::notes`] entry in HTML element content.
/// Escape all text and typeset the backtick-delimited Rust names as
/// inline code. Any unmatched delimiter stays in the text.
pub fn note_html(note: &str) -> String {
    let escaped = note.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut rest = escaped.as_str();
    let mut out = String::new();
    while let Some((prefix, after)) = rest.split_once('`') {
        let Some((name, suffix)) = after.split_once('`') else { break };
        out.push_str(prefix);
        out.push_str("<code dir=\"auto\">");
        out.push_str(name);
        out.push_str("</code>");
        rest = suffix;
    }
    out.push_str(rest);
    out
}

/// Default image tag for the docker backend.
const DEFAULT_RUNNER_IMAGE: &str = "rustviz/rustviz-runner:latest";

/// Tooltip + cross-panel highlighting glue for RustViz visualizations,
/// as a raw JS string. Embed this between `<script>…</script>` tags
/// in any HTML page that hosts a code panel + timeline panel pair
/// (whether they're rendered as `<object>` tags loading external
/// SVGs, or inlined directly as `<svg>` elements). Each visualization
/// pair is identified by a shared CSS class plus the `code_panel` /
/// `tl_panel` discriminator (e.g. `class="example-1 code_panel"`).
///
/// Call `helpers("example-1")` after the panels load. The mdBook
/// preprocessor and `rustviz html` use this script. The playground
/// ships a byte-identical copy.
pub const HELPERS_JS: &str = include_str!("helpers.js");

/// The drawing key shared with the playground. Include one popover per
/// page, a button per drawing and the renderer's stylesheet alongside CSS.
pub mod key {
    pub const BUTTON: &str = include_str!("key/button.html");
    pub const POPOVER: &str = include_str!("key/key.html");
    pub const CSS: &str = include_str!("key/key.css");
}

/// The usage-logging client, `rv-telemetry.js`, as a raw JS string. It does
/// nothing unless the page sets `window.RV_TELEMETRY_CONFIG.endpoint`
/// first, and nothing in this crate or the CLI includes it: only
/// mdbook-rustviz, and only when a book sets `telemetry-endpoint`. The
/// playground ships a byte-identical copy in
/// `playground/frontend/public/ex-assets/` (a corpus test checks it).
pub const TELEMETRY_JS: &str = include_str!("rv-telemetry.js");

/// Wall-clock cap on a sandboxed visualization request.
const RUNNER_TIMEOUT: Duration = Duration::from_secs(20);
/// Default cap on a local render (the user's own toolchain, not the sandbox).
/// Before #1979 local renders had no cap at all; 120 s proved too short for
/// large programs on loaded machines (Windows CI timed out 64 corpus renders).
/// Override with `RUSTVIZ_LOCAL_TIMEOUT_SECS`; `0` disables the cap.
const LOCAL_COMPILE_TIMEOUT: Duration = Duration::from_secs(600);

fn local_compile_timeout() -> Duration {
    match std::env::var("RUSTVIZ_LOCAL_TIMEOUT_SECS").ok().and_then(|s| s.trim().parse::<u64>().ok()) {
        Some(0) => Duration::from_secs(60 * 60 * 24 * 365),
        Some(secs) => Duration::from_secs(secs),
        None => LOCAL_COMPILE_TIMEOUT,
    }
}

/// Coarse classification of a [`Rustviz::new`] failure, for callers that
/// present failures differently (the playground picks an HTTP status and
/// a heading from it). Get it with [`error_kind`] or [`RvError::kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The user's program doesn't compile (type error, borrow-check
    /// error, syntax error, ...). Not a RustViz bug.
    DoesNotCompile,
    /// The program compiles but uses something the plugin can't handle
    /// yet (the plugin panicked). A RustViz limitation or bug.
    Unsupported,
    /// The compile didn't finish within the runner's time limit.
    Timeout,
    /// The sandbox / runner couldn't be started or is misconfigured.
    SandboxUnavailable,
    /// Anything else.
    Other,
}

impl ErrorKind {
    /// Stable kebab-case name, e.g. for an HTTP header or a CSS class.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::DoesNotCompile => "does-not-compile",
            ErrorKind::Unsupported => "unsupported",
            ErrorKind::Timeout => "timeout",
            ErrorKind::SandboxUnavailable => "sandbox-unavailable",
            ErrorKind::Other => "other",
        }
    }
}

/// Classify an error returned by [`Rustviz::new`]. Errors that didn't
/// come from RustViz itself (I/O, UTF-8, ...) are [`ErrorKind::Other`].
pub fn error_kind(err: &(dyn Error + 'static)) -> ErrorKind {
    err.downcast_ref::<RvError>()
        .map_or(ErrorKind::Other, RvError::kind)
}

/// First sentence of the [`RvError::DoesNotCompile`] message. Its
/// `Display` is this sentence, a blank line, then rustc's diagnostics.
pub const DOES_NOT_COMPILE_INTRO: &str = "This program doesn't compile, and RustViz only visualizes \
programs that rustc accepts, including the borrow checker. Here is rustc's error:";

/// Prefix of the line the plugin prints on stderr when it hits a construct
/// it can't handle (see `catch_plugin_panic` in rustviz-plugin/src/lib.rs;
/// keep the two in sync).
pub const UNSUPPORTED_PREFIX: &str = "rustviz: unsupported: ";

const ISSUES_URL: &str = "https://github.com/rustviz/rustviz/issues";

/// Error returned (boxed) by [`Rustviz::new`] for failures RustViz
/// recognizes. Downcast a `Box<dyn Error>` to this, or call
/// [`error_kind`], to branch on the kind.
#[derive(Debug)]
#[non_exhaustive]
pub enum RvError {
    /// The program doesn't compile; `diagnostics` is rustc's output with
    /// cargo's noise removed and the generated crate's path shown as
    /// `your code`.
    DoesNotCompile { diagnostics: String },
    /// The plugin can't visualize this program; `message` is a full,
    /// student-readable sentence (without [`UNSUPPORTED_PREFIX`]).
    Unsupported { message: String },
    /// The runner's time limit was hit.
    Timeout,
    /// The sandbox or runner couldn't be launched.
    SandboxUnavailable(String),
    /// `RV_RUNNER` / `RV_SANDBOX_CMD` are invalid.
    BadConfig(String),
    /// Setting up the temporary crate failed.
    FsError(String),
    /// Unclassified plugin failure (cleaned-up stderr, or a description).
    PluginError(String),
}

impl RvError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            RvError::DoesNotCompile { .. } => ErrorKind::DoesNotCompile,
            RvError::Unsupported { .. } => ErrorKind::Unsupported,
            RvError::Timeout => ErrorKind::Timeout,
            RvError::SandboxUnavailable(_) | RvError::BadConfig(_) => {
                ErrorKind::SandboxUnavailable
            }
            RvError::FsError(_) | RvError::PluginError(_) => ErrorKind::Other,
        }
    }
}

impl fmt::Display for RvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RvError::DoesNotCompile { diagnostics } => {
                write!(f, "{}\n\n{}", DOES_NOT_COMPILE_INTRO, diagnostics)
            }
            RvError::Unsupported { message } => write!(f, "{}", message),
            RvError::FsError(msg) => write!(f, "File system error: {}", msg),
            RvError::PluginError(msg) => write!(f, "{}", msg),
            RvError::Timeout => write!(f, "Visualization timed out"),
            RvError::SandboxUnavailable(msg) => write!(f, "Sandbox unavailable: {}", msg),
            RvError::BadConfig(msg) => write!(f, "Invalid runner configuration: {}", msg),
        }
    }
}

impl Error for RvError {}

/// Turn the stderr of a failed `cargo rv-plugin` run into an [`RvError`]:
///
/// 1. the plugin's `rustviz: unsupported:` line (or, from a plugin without
///    the panic handler, a raw `panicked at`) → [`RvError::Unsupported`];
/// 2. rustc diagnostics → [`RvError::DoesNotCompile`];
/// 3. anything else → [`RvError::PluginError`] with the same cleanup.
fn classify_failure(stderr: &str) -> RvError {
    let stderr = strip_ansi(stderr);
    if let Some(message) = stderr.lines().find_map(|l| {
        l.find(UNSUPPORTED_PREFIX)
            .map(|i| l[i + UNSUPPORTED_PREFIX.len()..].trim().to_string())
    }) {
        return RvError::Unsupported { message };
    }
    if let Some(detail) = raw_panic_detail(&stderr) {
        return RvError::Unsupported {
            message: format!(
                "RustViz can't visualize this program yet (internal error at {}). \
                 Please report it at {} with your snippet.",
                detail, ISSUES_URL
            ),
        };
    }
    let cleaned = clean_diagnostics(&stderr);
    // `error[E…]` covers type and borrow-check errors; "previous error"
    // (cargo's "due to N previous error(s)") also catches syntax errors,
    // which have no error code.
    if stderr.contains("error[E") || stderr.contains("previous error") {
        RvError::DoesNotCompile { diagnostics: cleaned }
    } else if cleaned.is_empty() {
        RvError::PluginError("The RustViz plugin failed without an error message.".to_string())
    } else {
        RvError::PluginError(cleaned)
    }
}

/// `"expr_visitor.rs:862: called `Option::unwrap()` on a `None` value"`
/// from a stock Rust panic message
/// (`thread 'rustc' (…) panicked at <file>:<line>:<col>:` + message line).
fn raw_panic_detail(stderr: &str) -> Option<String> {
    let mut lines = stderr.lines();
    let at = lines.find_map(|l| l.split_once("panicked at ").map(|(_, rest)| rest))?;
    let at = at.trim().trim_end_matches(':');
    // `<path>:<line>:<col>` → `<file name>:<line>`.
    let mut parts = at.rsplitn(3, ':');
    let loc = match (parts.next(), parts.next(), parts.next()) {
        (Some(_col), Some(line), Some(path)) => {
            let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
            format!("{}:{}", file, line)
        }
        _ => at.to_string(),
    };
    let msg = lines.next().unwrap_or("").trim();
    Some(if msg.is_empty() { loc } else { format!("{}: {}", loc, msg) })
}

/// Remove ANSI color escapes (`ESC [ … letter`), in case a caller forced
/// cargo's color output on.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Keep rustc's diagnostics, drop cargo's and the plugin's noise, and show
/// the generated crate's source file as `your code`.
fn clean_diagnostics(stderr: &str) -> String {
    const CARGO_PROGRESS: &[&str] = &[
        "Compiling ", "Checking ", "Finished ", "Blocking ", "Updating ", "Locking ",
        "Downloading ", "Downloaded ", "Running ", "Fresh ", "Adding ", "Creating ",
    ];
    let mut kept: Vec<String> = Vec::new();
    let mut in_caused_by = false;
    for line in stderr.lines() {
        let t = line.trim_start();
        if in_caused_by {
            // cargo indents the body of a "Caused by:" block.
            if line.starts_with(' ') || t.is_empty() {
                continue;
            }
            in_caused_by = false;
        }
        if t.starts_with("Caused by:") {
            in_caused_by = true;
            continue;
        }
        if CARGO_PROGRESS.iter().any(|p| t.starts_with(p))
            || t.starts_with("error: could not compile `")
            || t.starts_with("warning: build failed")
            || t.contains("-Ztrack-diagnostics: created at")
            || t.starts_with("note: run with `RUST_BACKTRACE=1`")
        {
            continue;
        }
        kept.push(rewrite_crate_paths(line));
    }
    // Dropping a trailing `= note:` can leave a dangling `  |` gutter line
    // at the end of a diagnostic; rustc never ends one that way.
    let mut out: Vec<&str> = Vec::new();
    for (i, line) in kept.iter().enumerate() {
        let next_blank = kept.get(i + 1).is_none_or(|n| n.trim().is_empty());
        if line.trim() == "|" && next_blank {
            continue;
        }
        if line.trim().is_empty() && out.last().is_none_or(|l| l.trim().is_empty()) {
            continue;
        }
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

/// Replace the generated crate's `src/lib.rs` (relative, as cargo reports
/// it, or absolute, e.g. `/tmp/.tmpXYZ/user-code/src/lib.rs`) with
/// `your code`, keeping any `:line:col` suffix. Windows paths
/// (`src\\lib.rs`, `C:\\...\\user-code\\src\\lib.rs`) are handled too.
fn rewrite_crate_paths(line: &str) -> String {
    const FILES: [&str; 2] = ["src/lib.rs", "src\\lib.rs"];
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some((i, file)) = FILES
        .iter()
        .filter_map(|f| rest.find(f).map(|i| (i, *f)))
        .min_by_key(|(i, _)| *i)
    {
        let end = i + file.len();
        let start = rest[..i]
            .rfind(|c: char| c.is_whitespace() || "`'\"(=".contains(c))
            .map_or(0, |j| j + 1);
        let token = &rest[start..end];
        let boundary_ok = rest[end..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        let norm = token.replace('\\', "/");
        let ours = norm == "src/lib.rs" || norm == "./src/lib.rs" || norm.ends_with("user-code/src/lib.rs");
        out.push_str(&rest[..start]);
        if ours && boundary_ok {
            out.push_str("your code");
        } else {
            out.push_str(token);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// One definition in the selected file, including functions without a
/// timeline. Two definitions may share a heading, for instance when a
/// module file is loaded twice. Use `owner` to identify a definition.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Function {
    pub owner: u32,
    pub name: String,
    pub heading: Heading,
    #[serde(flatten)]
    pub decision: Decision,
    pub drawn: bool,
    pub notice: Option<Notice>,
    /// An independently recovered obstruction, when available.
    /// Uses the same coordinates as `heading`.
    pub notice_site: Option<Heading>,
}

/// Physical rows (one-based, inclusive) and UTF-8 byte range (zero-based,
/// end excluded) in the file after rustc removes a BOM and normalizes CRLF.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Heading {
    pub first: usize,
    pub last: usize,
    pub start: usize,
    pub end: usize,
}

/// Source and resource classification, including limits on the
/// checked page. For inclusion in the timeline consult [`Function::drawn`].
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(tag = "decision")]
pub enum Decision {
    Inside,
    /// The author omitted a drawing. If `hidden` is true, the helper's
    /// source rows are empty and keep their physical numbers.
    Author { line: usize, hidden: bool },
    Outside,
    Unchecked,
    /// RustViz failed while drawing or checking this function.
    InternalError,
    Crowded { line: usize, transfers: usize, limit: usize },
    TooLarge { dimension: String, measured: usize, limit: usize },
}

/// A reason printed on the page. Author omissions are silent.
/// A specific reason can name a proven obstacle even when an earlier
/// membership test already failed. Consult [`Decision::Outside`]
/// to group all such omissions, including the general [`Notice::Outside`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
pub enum Notice {
    Outside,
    EarlyReturn,
    Loop,
    Generic,
    Destructure,
    And,
    Or,
    IfWildcard,
    Guard,
    PatternOr,
    PatternRange,
    PatternConstant,
    CoveredArm,
    WildSubject,
    WildValue,
    SingleCase,
    ReceiverChoice,
    IndexChoice,
    IndexedChoice,
    FieldChoice,
    UnitArgument,
    FormatArgument,
    VectorRepeat,
    Unreachable,
    StringComparison,
    NotPosition,
    IfArgument,
    MatchArgument,
    IfWithReference,
    MatchWithReference,
    TestChoice,
    CalculationChoice,
    AssignmentValue,
    PatternBinding,
    PatternFields,
    Field(FieldLimit),
    BlockAssignment,
    ReassignedReference,
    MutableBlock,
    /// The method or associated function belongs to a trait implementation.
    Impl,
    /// Older pages omitted a copy through a returned reference.
    ResultPlace,
    /// A result could extend a reborrow through a mutable pointer.
    MutableSupplier,
    DropCall,
    VectorElements,
    Repeated,
    Substitution,
    DropHint,
    Crowded,
    TooLong,
    TooManyBranches,
    PageLimit,
    Unchecked,
    InternalError,
}

/// Written use of a field outside the fragment that can be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
pub enum FieldLimit {
    Pattern,
    Update,
    Reference,
    Through,
    Temporary,
    Packed,
    Base,
}

/// A rendered RustViz visualization: the code panel, the timeline
/// panel, and the SVG height needed to display them together.
///
/// Construct via [`Rustviz::new`]. The two SVG strings are designed
/// to be rendered side by side; see [`HELPERS_JS`] for the tooltip
/// + cross-panel-highlighting glue you'll want to drop on the page
/// alongside them.
#[derive(Debug)]
pub struct Rustviz {
    code_panel: String,
    timeline_panel: String,
    height: i32,
    notes: Vec<String>,
    inventory: Vec<Function>,
    author_warnings: Vec<(usize, String)>,
    internal_errors: Vec<(usize, String)>,
}

impl Rustviz {
    /// Failures of individual drawings, by physical source line. These
    /// come from the plugin's stderr and belong in the host's build log.
    pub fn internal_errors(&self) -> &[(usize, String)] {
        &self.internal_errors
    }

    /// Advice on ineffective directives, by physical source line.
    /// Build tools can add the author's filename. These messages
    /// belong in the build output, outside the student's page.
    pub fn author_warnings(&self) -> &[(usize, String)] {
        &self.author_warnings
    }

    /// Render `code_str` (a single Rust source file's contents)
    /// through the RustViz plugin and return the two SVG panels.
    ///
    /// Backend selection is governed by the `RV_RUNNER` env var
    /// (default `local` — see crate-level docs for the security
    /// implications). Both backends require the nightly toolchain
    /// pinned by `rust-toolchain.toml`; the `local` backend
    /// additionally needs `cargo rv-plugin` on `PATH`.
    pub fn new(code_str: &str) -> Result<Rustviz, Box<dyn Error>> {
        Self::new_with_cancellation(code_str, &AtomicBool::new(false))
    }

    /// Render with a caller-supplied cancellation flag. Setting the flag
    /// stops the runner and cleans up its local crate before returning.
    pub fn new_with_cancellation(
        code_str: &str,
        cancelled: &AtomicBool,
    ) -> Result<Rustviz, Box<dyn Error>> {
        let raw = match runner_backend()?.as_str() {
            "docker" => run_docker(code_str, cancelled)?,
            "sandbox" => run_sandbox(code_str, cancelled)?,
            "local" => run_local(code_str, cancelled)?,
            other => {
                return Err(Box::new(RvError::BadConfig(format!(
                    "RV_RUNNER must be \"docker\", \"sandbox\" or \"local\" (got {:?})",
                    other
                ))));
            }
        };
        read_page(raw)
    }

    /// Run the local backend with an already selected plugin command.
    /// Used by integration tests to select the installed build explicitly.
    #[doc(hidden)]
    pub fn new_with_local_plugin(code_str: &str, plugin: Command) -> Result<Rustviz, Box<dyn Error>> {
        let raw = run_local_in(
            tempdir()?,
            code_str,
            |cwd| configure_plugin_command(plugin, cwd),
            local_compile_timeout(),
            &AtomicBool::new(false),
        )?;
        read_page(raw)
    }

    /// SVG markup for the code panel — the source listing with
    /// per-variable colored spans that the helpers script
    /// highlights on hover.
    pub fn code_panel_string(&self) -> String {
        self.code_panel.clone()
    }

    /// SVG markup for the timeline panel. Each drawn binding has
    /// a column. A discarded String result gets a column of its own.
    pub fn timeline_panel_string(&self) -> String {
        self.timeline_panel.clone()
    }

    /// Height in pixels needed to render both panels without
    /// clipping. The two panels share this height; pass it to your
    /// container element when laying them out side by side.
    pub fn height(&self) -> i32 {
        self.height
    }

    /// Plain text to display next to the panels, including the reasons
    /// for omitted functions. Use [`note_html`] for HTML element content.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The ordered definitions and their individual decisions.
    pub fn inventory(&self) -> &[Function] {
        &self.inventory
    }

    /// The moves page has no old-style loan facts.
    #[deprecated(note = "Use inventory() or cargo rv-plugin --lesson checked. The previous fact schema has been retired.")]
    pub fn facts(&self) -> Option<&serde_json::Value> {
        None
    }
}

fn runner_backend() -> Result<String, Box<dyn Error>> {
    // Default = `local` (fast, no Docker dep). Callers that handle
    // untrusted input — i.e. the playground — explicitly set
    // `RV_RUNNER=docker` to opt into the sandboxed backend.
    Ok(env::var("RV_RUNNER").unwrap_or_else(|_| "local".to_string()))
}

/// Docker path (local dev; formerly Fly production): spawn a sandboxed container,
/// pipe the user's source on stdin, capture stdout. Container flags must be
/// kept in sync with the guarantees described in playground/SECURITY.md.
fn run_docker(code_str: &str, cancelled: &AtomicBool) -> Result<Output, Box<dyn Error>> {
    let image = env::var("RV_RUNNER_IMAGE").unwrap_or_else(|_| DEFAULT_RUNNER_IMAGE.to_string());
    let mut cmd = Command::new("docker");
    cmd.args([
        "run",
        "--rm",
        "-i",
        "--network=none",
        "--env=RUSTVIZ_STRICT",
        "--read-only",
        "--memory=512m",
        "--memory-swap=512m",
        "--cpus=1",
        "--pids-limit=64",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--tmpfs=/work:rw,size=128m,mode=1777",
        "--tmpfs=/tmp:rw,size=32m",
        &image,
    ]);
    run_sandboxed(cmd, code_str, "docker", cancelled)
}

/// Production path (Cloud Run): run the runner script inside a
/// per-request sandbox whose launcher is given by `RV_SANDBOX_CMD`, an
/// argv prefix split on whitespace. On Cloud Run that is the built-in
/// launcher, e.g.
///
/// ```text
/// RV_SANDBOX_CMD="/usr/local/gcp/bin/sandbox do --env PATH=… --"
/// ```
///
/// which gives each request a fresh sandbox with no network egress, a
/// read-only view of the image, a private writable /tmp, and no access to
/// the service's env, secrets or metadata server. Any launcher with the
/// same "prefix + command" shape (bubblewrap, nsjail, firejail) works.
///
/// Fails closed: an unset or empty `RV_SANDBOX_CMD` is a configuration
/// error, never "run unsandboxed".
fn run_sandbox(code_str: &str, cancelled: &AtomicBool) -> Result<Output, Box<dyn Error>> {
    let prefix = env::var("RV_SANDBOX_CMD").unwrap_or_default();
    let mut argv = prefix.split_whitespace();
    let program = argv.next().ok_or_else(|| {
        RvError::BadConfig("RV_RUNNER=sandbox requires RV_SANDBOX_CMD".to_string())
    })?;
    let script =
        env::var("RV_RUNNER_SCRIPT").unwrap_or_else(|_| "/usr/local/bin/rv-runner".to_string());
    let mut cmd = Command::new(program);
    cmd.args(argv).arg(script);
    run_sandboxed(cmd, code_str, "sandbox launcher", cancelled)
}

/// Printed on stderr by playground/runner/rv-runner.sh when its inner
/// timeout kills the plugin.
const RUNNER_TIMEOUT_SENTINEL: &str = "rustviz-runner: compile timed out";

/// Cap on a complete reply. Also bound the diagnostic stream. The
/// launcher passes this same cap to the page check via rv-runner.
const MAX_STREAM_BYTES: usize = 4 * 1024 * 1024;

fn run_sandboxed(
    mut cmd: Command,
    code_str: &str,
    what: &str,
    cancelled: &AtomicBool,
) -> Result<Output, Box<dyn Error>> {
    cmd.arg(MAX_STREAM_BYTES.to_string());
    let output = run_with_deadline(cmd, code_str, RUNNER_TIMEOUT, MAX_STREAM_BYTES, Some(what), cancelled)?;
    // Some launchers report success even on failure of the program.
    if !output.status.success() || output.stdout.iter().all(u8::is_ascii_whitespace) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // rv-runner can hit its own deadline before the outer launcher does.
        if output.status.code() == Some(124) || stderr.contains(RUNNER_TIMEOUT_SENTINEL) {
            return Err(Box::new(RvError::Timeout));
        }
        return Err(Box::new(classify_failure(&stderr)));
    }
    Ok(output)
}

/// Drain even after overflow so the child can finish. Never hand out
/// a prefix, even one that happens to parse as a complete answer.
fn drain_stream<R: Read + Send + 'static>(mut r: R, limit: usize) -> thread::JoinHandle<Result<Vec<u8>, RvError>> {
    thread::spawn(move || {
        let mut kept = Vec::new();
        let mut overflow = false;
        let mut buf = [0u8; 16 * 1024];
        loop {
            match r.read(&mut buf) {
                Ok(0) => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(RvError::PluginError(format!("RustViz couldn’t read the complete reply ({e})."))),
                Ok(n) => {
                    let room = limit.saturating_sub(kept.len());
                    overflow |= n > room;
                    if !overflow {
                        kept.extend_from_slice(&buf[..n]);
                    }
                }
            }
        }
        if overflow {
            return Err(RvError::Unsupported {
                message: "The reply is too large for the playground. Please try a smaller example.".into(),
            });
        }
        Ok(kept)
    })
}

/// Run `cmd` with `code_str` on stdin. The deadline covers the launcher
/// and its pipes, which a descendant can keep open after it exits.
///
/// * stdin, stdout and stderr are each serviced on their own thread, so a
///   child that writes more than a pipe buffer before exiting can't
///   deadlock against us.
/// * On Unix and Windows the launcher and its descendants run in their
///   own process group or job, which is stopped at the deadline or on
///   cancellation. Some launchers start work that can outlive the
///   client, as with a container started by `docker run`. To bound
///   that work too, `rv-runner.sh` wraps the plugin in `timeout`.
fn run_with_deadline(
    mut cmd: Command,
    code_str: &str,
    timeout: Duration,
    stream_limit: usize,
    sandbox: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<Output, Box<dyn Error>> {
    let interrupted = || io::Error::new(io::ErrorKind::Interrupted, "Visualization interrupted");
    if cancelled.load(Ordering::Relaxed) {
        return Err(Box::new(interrupted()));
    }
    let deadline = Instant::now() + timeout;
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let spawn_error = |e| -> Box<dyn Error> {
        match sandbox {
            Some(what) => Box::new(RvError::SandboxUnavailable(format!("failed to spawn {what}: {e}"))),
            None => Box::new(e),
        }
    };
    #[cfg(windows)]
    let (mut child, job) = runner_windows::Job::spawn(&mut cmd).map_err(spawn_error)?;
    #[cfg(not(windows))]
    let mut child = cmd.spawn().map_err(spawn_error)?;

    let mut stdin = child.stdin.take().expect("piped stdin");
    let input = code_str.as_bytes().to_vec();
    let writer = thread::spawn(move || stdin.write_all(&input));
    let out = drain_stream(child.stdout.take().expect("piped stdout"), stream_limit);
    let err = drain_stream(child.stderr.take().expect("piped stderr"), stream_limit);

    let status = loop {
        if cancelled.load(Ordering::Relaxed) {
            break Err(Box::new(interrupted()) as Box<dyn Error>);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break Err(Box::new(RvError::Timeout));
        }
        match child.try_wait() {
            Ok(Some(status)) if writer.is_finished() && out.is_finished() && err.is_finished() => break Ok(status),
            Ok(_) => thread::sleep(remaining.min(Duration::from_millis(20))),
            Err(e) => break Err(Box::new(e)),
        }
    };
    let status = match status {
        Ok(status) => status,
        Err(e) => {
            #[cfg(unix)]
            kill_process_group(&child);
            #[cfg(windows)]
            job.terminate();
            let _ = child.kill();
            let _ = child.wait();
            // An escaped descendant may still own a pipe. Joining its
            // reader or writer here would undo the deadline.
            return Err(e);
        }
    };
    let pipe_error = |_| RvError::PluginError("RustViz couldn’t finish transferring this example.".into());
    let written = writer.join().map_err(pipe_error)?;
    let stdout = out.join().map_err(pipe_error)??;
    let stderr = err.join().map_err(pipe_error)??;
    // A failed launcher may close its input early. Keep that
    // diagnostic. On success require the entire source transfer.
    if status.success() {
        written.map_err(|e| RvError::PluginError(format!("RustViz couldn’t send the whole example ({e}).")))?;
    }
    Ok(Output { status, stdout, stderr })
}

#[cfg(unix)]
fn kill_process_group(child: &std::process::Child) {
    // process_group(0) above made the child's pid its pgid.
    let pgid = child.id() as libc::pid_t;
    // SAFETY: plain syscall; a stale pgid just yields ESRCH.
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
}

/// Run the local plugin against a temporary crate. Proc macros in user
/// code execute with the same permissions as the host process.
fn run_local(code_str: &str, cancelled: &AtomicBool) -> Result<Output, Box<dyn Error>> {
    run_local_in(tempdir()?, code_str, plugin_command, local_compile_timeout(), cancelled)
}

fn run_local_in(
    tempdir: TempDir,
    code_str: &str,
    plugin: impl FnOnce(&Path) -> Command,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<Output, Box<dyn Error>> {
    let root = tempdir.path();
    let result = (|| -> Result<Output, Box<dyn Error>> {
        let cwd = prepare_local_crate(root, code_str)?;
        // Trusted local callers can render figures larger than the
        // sandbox output limit.
        let output = run_with_deadline(plugin(&cwd), "", timeout, usize::MAX, None, cancelled)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(Box::new(classify_failure(&stderr)));
        }
        Ok(output)
    })();
    let path = root.display().to_string();
    match (result, tempdir.close()) {
        (result, Ok(())) => result,
        (result, Err(cleanup)) => {
            let cleanup = format!("could not remove local render crate at {path}: {cleanup}");
            let message = match result {
                Ok(_) => cleanup,
                Err(render) => format!("{render}\n\n{cleanup}"),
            };
            Err(Box::new(RvError::FsError(message)))
        }
    }
}

fn prepare_local_crate(root: &Path, code_str: &str) -> Result<PathBuf, Box<dyn Error>> {
    let cwd = root.join("user-code");
    let src = cwd.join("src");
    fs::create_dir_all(&src)?;
    // Keep diagnostics named for the user's code. An explicit workspace
    // root also lets this crate build when TMPDIR is inside a workspace.
    fs::write(cwd.join("Cargo.toml"),
        "[package]\nname = \"user-code\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n")?;
    fs::write(cwd.join("rust-toolchain.toml"), TOOLCHAIN)?;
    fs::write(src.join("lib.rs"), code_str)?;
    Ok(cwd)
}

/// `cargo rv-plugin` in the temp crate `cwd`. The temp crate has its own
/// `target/`; an inherited `CARGO_TARGET_DIR` would make every render share
/// one target dir under the same crate name, so concurrent renders race and
/// a crate cargo thinks is fresh never runs the driver (empty stdout, #1494).
fn plugin_command(cwd: &Path) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin");
    configure_plugin_command(cmd, cwd)
}

fn configure_plugin_command(mut cmd: Command, cwd: &Path) -> Command {
    cmd
        // Let rustc choose the target of this standalone example at
        // name resolution. A real Cargo project supplies its own.
        .arg("--snippet")
        // Plain diagnostics: these end up in user-facing error cards, and
        // CI (or a user's shell) may set CARGO_TERM_COLOR=always.
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .current_dir(cwd);
    cmd
}

/// Wire format from rustviz-plugin/src/steps/audit. Require the
/// inventory even for an empty file. A pre-cutover plugin could
/// otherwise give the host a page that its helper cannot read.
#[derive(serde::Deserialize)]
struct PluginOutput {
    code_panel: String,
    timeline_panel: String,
    height: i32,
    #[serde(default)]
    notes: Vec<String>,
    inventory: Vec<Function>,
    #[serde(default)]
    author_warnings: Vec<(usize, String)>,
}

// Both local and sandboxed hosts have a snippet, not a file named
// src/lib.rs. Keep only the plugin's own lines for omitted drawings.
// The inventory alone determines whether a drawing was omitted.
fn read_page(output: Output) -> Result<Rustviz, Box<dyn Error>> {
    let mut page = parse_output(&output.stdout)?;
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        let Some((row, why)) = line.strip_prefix("rustviz: snippet:").and_then(|s| s.split_once(": ")) else {
            continue;
        };
        let Ok(row) = row.parse::<usize>() else { continue };
        if page.inventory.iter().any(|f| f.heading.first == row && f.decision == Decision::InternalError) {
            page.internal_errors.push((row, why.into()));
        }
    }
    Ok(page)
}

fn parse_output(stdout: &[u8]) -> Result<Rustviz, Box<dyn Error>> {
    if stdout.iter().all(u8::is_ascii_whitespace) {
        // Not a version mismatch (an old plugin prints something): cargo
        // succeeded without the driver running, or the plugin printed nothing.
        return Err(Box::new(RvError::PluginError(
            "the plugin produced no output".to_string(),
        )));
    }
    let out: PluginOutput = serde_json::from_slice(stdout).map_err(|e| {
        if e.is_eof() {
            return RvError::PluginError("RustViz received an incomplete page. Please try again.".into());
        }
        RvError::PluginError(format!(
            "couldn't read the plugin's output ({e}); the installed rustviz plugin \
             probably doesn't match this rustviz-lib. Reinstall it (`rustviz init`, \
             or `cargo install --locked --force --path rustviz-plugin`)"
        ))
    })?;
    Ok(Rustviz {
        code_panel: out.code_panel,
        timeline_panel: out.timeline_panel,
        height: out.height,
        notes: out.notes,
        inventory: out.inventory,
        author_warnings: out.author_warnings,
        internal_errors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_names_are_escaped_inline_code() {
        let note = "Outside <T> & `m::<i32>`, `</code><script>`.";
        assert_eq!(note_html(note),
            "Outside &lt;T&gt; &amp; <code dir=\"auto\">m::&lt;i32&gt;</code>, <code dir=\"auto\">&lt;/code&gt;&lt;script&gt;</code>.");
        assert_eq!(note_html("See `a & b."), "See `a &amp; b.");
    }

    /// The panels are JSON string fields, so nothing the user writes (a
    /// `:::` in a comment, say, which the old `<code>:::<timeline>` framing
    /// split on: #181) can be mistaken for structure.
    #[test]
    fn parse_output_reads_plugin_json() {
        let code = "<svg><text>// a ::: b \"x:::y\"</text></svg>";
        let timeline = "<svg height=\"42px\"><g/></svg>";
        let out = format!(
            "{}\n",
            serde_json::json!({ "code_panel": code, "timeline_panel": timeline, "height": 42, "inventory": [] })
        );
        let rv = parse_output(out.as_bytes()).expect("parse");
        assert_eq!(rv.code_panel, code);
        assert_eq!(rv.timeline_panel, timeline);
        assert_eq!(rv.height, 42);
        assert!(rv.notes().is_empty());
        assert!(rv.inventory().is_empty());
    }

    #[test]
    fn parse_output_keeps_drawing_decisions_separate_from_membership() {
        let out = serde_json::json!({
            "code_panel": "<svg/>", "timeline_panel": "<svg/>", "height": 42,
            "notes": ["Could not check `f::<T>`."],
            "inventory": [{
                "owner": 7, "name": "f", "decision": "Inside", "drawn": false,
                "notice": "Unchecked", "heading": {"first": 1, "last": 1, "start": 0, "end": 6}
            }]
        });
        let page = parse_output(out.to_string().as_bytes()).unwrap();
        assert_eq!(page.notes(), &["Could not check `f::<T>`."]);
        let f = &page.inventory()[0];
        assert_eq!(f.decision, Decision::Inside);
        assert!(!f.drawn);
        assert_eq!(f.notice, Some(Notice::Unchecked));
    }

    #[test]
    fn snippet_diagnostics_have_original_rows_and_do_not_enter_the_notice() {
        let note = "Not drawn because of an error in RustViz: `lend`.";
        let page = serde_json::json!({
            "code_panel": "<svg/>", "timeline_panel": "<svg/>", "height": 42,
            "notes": [note],
            "inventory": [{
                "owner": 3, "name": "lend", "decision": "InternalError", "drawn": false,
                "notice": "InternalError", "heading": {"first": 4, "last": 4, "start": 9, "end": 16}
            }]
        });
        let detail = "couldn't draw lend (internal error at steps/page/svg/mod.rs:45: missing label).";
        let output = Output {
            status: Default::default(),
            stdout: page.to_string().into_bytes(),
            stderr: format!("warning: unused\nrustviz: snippet:2: other\nrustviz: snippet:4: {detail}\n").into_bytes(),
        };
        let received = read_page(output).unwrap();
        assert_eq!(received.notes(), &[note]);
        assert_eq!(received.internal_errors(), &[(4, detail.to_owned())]);
        let strict = classify_failure(&format!(
            "error: {UNSUPPORTED_PREFIX}RustViz couldn’t verify this page (internal error at steps/page/svg/mod.rs:45: missing label). Please report it.\nerror: could not compile due to 1 previous error"
        ));
        assert_eq!(strict.kind(), ErrorKind::Unsupported);
        assert!(strict.to_string().contains("internal error at steps/page/svg/mod.rs:45"));
    }

    #[test]
    fn a_receiver_needs_eof_at_or_before_the_limit() {
        let reply = br#"{"code_panel":"<svg/>","timeline_panel":"<svg/>","height":64,"inventory":[]}"#;
        let read = |n| drain_stream(reply.as_slice().chain(b"\n".as_slice()), n).join().unwrap();
        let full = read(reply.len() + 1).unwrap();
        assert!(parse_output(&full).is_ok());
        // The final LF still counts even if the prefix is valid JSON.
        let failure = read(reply.len()).unwrap_err();
        assert!(failure.to_string().contains("too large"));
        let e = parse_output(&reply[..reply.len() - 1]).unwrap_err();
        assert!(e.to_string().contains("incomplete"));
        assert!(!e.to_string().contains("Reinstall"));

        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("read failed"))
            }
        }
        let read = drain_stream(reply.as_slice().chain(Broken), usize::MAX);
        assert!(read.join().unwrap().unwrap_err().to_string().contains("read failed"));
    }

    #[test]
    fn panels_without_an_inventory_need_a_matching_plugin() {
        let err = parse_output(br#"{"code_panel": "<svg/>", "timeline_panel": "<svg/>", "height": 42}"#)
            .unwrap_err();
        assert!(err.to_string().contains("Reinstall"), "{err}");
    }

    /// Output from a plugin that predates the JSON format must be an error
    /// that says to reinstall, not a half-parsed visualization.
    #[test]
    fn parse_output_rejects_old_plugin_output() {
        let err = parse_output(b"<svg></svg>:::<svg height=\"42px\"></svg>\n")
            .err()
            .expect("must not parse");
        assert!(err.to_string().contains("Reinstall"), "{err}");
    }

    /// An empty stdout is not a version mismatch (#1494): it must not send
    /// the reader to reinstall the plugin.
    #[test]
    fn parse_output_empty_is_not_a_reinstall_hint() {
        let err = parse_output(b"\n").err().expect("must not parse");
        assert!(err.to_string().contains("no output"), "{err}");
        assert!(!err.to_string().contains("Reinstall"), "{err}");
    }

    /// The child must not inherit a shared target dir (#1494).
    #[test]
    fn plugin_command_drops_shared_target_dir() {
        let cmd = plugin_command(Path::new("."));
        for k in ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"] {
            let v = cmd.get_envs().find(|(n, _)| *n == k);
            assert_eq!(v, Some((std::ffi::OsStr::new(k), None)), "{k} not removed");
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_render_removes_its_crate_on_exit_and_timeout() {
        for (script, expected, timeout) in [
            ("printf result", None, RUNNER_TIMEOUT),
            ("echo 'error[E0382]: borrow of moved value' >&2; exit 1", Some(ErrorKind::DoesNotCompile), RUNNER_TIMEOUT),
            ("sleep 2", Some(ErrorKind::Timeout), Duration::from_millis(100)),
            // The launcher exits successfully, but its child inherits the pipes.
            ("sleep 2 &", Some(ErrorKind::Timeout), Duration::from_millis(100)),
        ] {
            let temp = tempdir().unwrap();
            let root = temp.path().to_path_buf();
            let result = run_local_in(temp, "fn main() {}", |cwd| {
                assert!(cwd.join("src/lib.rs").is_file());
                let mut cmd = Command::new("sh");
                cmd.current_dir(cwd).args(["-c", script]);
                cmd
            }, timeout, &AtomicBool::new(false));
            match expected {
                Some(kind) => {
                    let error = result.unwrap_err();
                    assert_eq!(error_kind(error.as_ref()), kind, "{error}");
                }
                None => assert_eq!(result.unwrap().stdout, b"result"),
            }
            assert!(!root.exists(), "render left {} behind", root.display());
        }
    }

    /// Pin: the channel from `rust-toolchain.toml` parses as a
    /// non-empty `nightly-…` string. Catches a future malformed
    /// edit to that file before it hits the rustup invocation
    /// in `rustviz init`.
    #[test]
    fn channel_is_a_nightly() {
        let c = toolchain_channel();
        assert!(
            c.starts_with("nightly-"),
            "expected nightly-* channel, got {:?}",
            c
        );
        assert!(c.len() > "nightly-".len(), "channel suspiciously short: {:?}", c);
    }

    /// Pin: the rustc plugin needs all three of these components;
    /// dropping any of them silently in `rust-toolchain.toml`
    /// would manifest as a confusing build failure later.
    #[test]
    fn components_include_required_set() {
        let c = toolchain_components();
        for required in ["rust-src", "rustc-dev", "llvm-tools-preview"] {
            assert!(
                c.contains(&required),
                "missing required toolchain component {:?}; got {:?}",
                required,
                c
            );
        }
    }

    /// The crate ships its own copy of `rust-toolchain.toml` so the
    /// `include_str!` above survives `cargo publish`, but rustup reads
    /// the workspace-root copy when running cargo from the repo root.
    /// Drift between the two would mean the published lib pins one
    /// nightly while local builds resolve another — assert they match
    /// whenever the workspace copy is reachable (i.e. checkout-mode
    /// builds; published-crate builds skip the check silently).
    #[test]
    fn toolchain_files_match_in_workspace() {
        let workspace_copy = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("rust-toolchain.toml");
        if let Ok(workspace) = std::fs::read_to_string(&workspace_copy) {
            assert_eq!(
                workspace.trim(),
                TOOLCHAIN.trim(),
                "rustviz-lib/rust-toolchain.toml is out of sync with the workspace copy at {}; \
                 run scripts/bump-nightly.sh or copy the file manually",
                workspace_copy.display()
            );
        }
    }

    // ---- Failure classification. Fixtures are real `cargo rv-plugin`
    // stderr captured from the plugin (see tests/fixtures/stderr/).

    fn fixture(name: &str) -> &'static str {
        match name {
            "borrowck_e0499" => include_str!("../tests/fixtures/stderr/borrowck_e0499.txt"),
            "type_error_e0308" => include_str!("../tests/fixtures/stderr/type_error_e0308.txt"),
            "use_after_move_e0382" => {
                include_str!("../tests/fixtures/stderr/use_after_move_e0382.txt")
            }
            "syntax_error" => include_str!("../tests/fixtures/stderr/syntax_error.txt"),
            "unsupported" => include_str!("../tests/fixtures/stderr/unsupported.txt"),
            "raw_panic" => include_str!("../tests/fixtures/stderr/raw_panic.txt"),
            other => panic!("no fixture {}", other),
        }
    }

    /// Noise that must never reach a student, whatever the kind.
    fn assert_no_noise(msg: &str) {
        for noise in [
            "-Ztrack-diagnostics",
            "RUST_BACKTRACE",
            "could not compile",
            "Caused by",
            "process didn't exit",
            "rv-plugin-driver",
            "src/lib.rs",
            "panicked at",
        ] {
            assert!(!msg.contains(noise), "{:?} leaked into:\n{}", noise, msg);
        }
    }

    fn does_not_compile(name: &str) -> String {
        match classify_failure(fixture(name)) {
            RvError::DoesNotCompile { diagnostics } => diagnostics,
            other => panic!("{}: expected DoesNotCompile, got {:?}", name, other),
        }
    }

    #[test]
    fn borrowck_error_is_does_not_compile() {
        let d = does_not_compile("borrowck_e0499");
        assert_no_noise(&d);
        assert!(d.starts_with("error[E0499]: cannot borrow `s` as mutable more than once"));
        assert!(d.contains(" --> your code:5:14\n"), "{}", d);
        assert!(d.contains("second mutable borrow occurs here"));
        assert!(d.contains("For more information about this error, try `rustc --explain E0499`."));
        // The `  |` gutter that preceded the dropped note goes too.
        assert!(d.contains("first borrow later used here\n\nFor more"), "{}", d);
    }

    #[test]
    fn type_error_is_does_not_compile() {
        let d = does_not_compile("type_error_e0308");
        assert_no_noise(&d);
        assert!(d.starts_with("error[E0308]: mismatched types\n --> your code:2:18"), "{}", d);
        assert!(d.contains("expected `i32`, found `&str`"));
    }

    #[test]
    fn use_after_move_keeps_other_notes_and_help() {
        let d = does_not_compile("use_after_move_e0382");
        assert_no_noise(&d);
        assert!(d.contains("  |\n  = note: this error originates in the macro"), "{}", d);
        assert!(d.contains("help: consider cloning the value"));
        assert!(d.contains("let s2 = s1.clone();"));
    }

    #[test]
    fn syntax_error_without_code_is_does_not_compile() {
        let d = does_not_compile("syntax_error");
        assert_no_noise(&d);
        assert!(d.starts_with("error: expected expression, found `;`\n --> your code:1:21"), "{}", d);
    }

    #[test]
    fn does_not_compile_display_leads_with_explanation() {
        let e = classify_failure(fixture("borrowck_e0499"));
        assert_eq!(e.kind(), ErrorKind::DoesNotCompile);
        let shown = e.to_string();
        assert!(shown.starts_with(DOES_NOT_COMPILE_INTRO));
        assert!(shown.starts_with("This program doesn't compile, and RustViz only visualizes programs that rustc accepts, including the borrow checker."));
        assert!(shown.contains(":\n\nerror[E0499]"));
        let boxed: Box<dyn Error> = Box::new(e);
        assert_eq!(error_kind(boxed.as_ref()), ErrorKind::DoesNotCompile);
    }

    #[test]
    fn plugin_unsupported_line_is_unsupported() {
        let e = classify_failure(fixture("unsupported"));
        assert_eq!(e.kind(), ErrorKind::Unsupported);
        let shown = e.to_string();
        assert_no_noise(&shown);
        assert_eq!(
            shown,
            "RustViz can't visualize this program yet (internal error at expr_visitor.rs:862: \
             called `Option::unwrap()` on a `None` value). Please report it at \
             https://github.com/rustviz/rustviz/issues with your snippet."
        );
    }

    /// A panic the plugin's handler didn't catch (older plugin, or a panic
    /// outside the visitor) still reads as "unsupported", not as a compile
    /// error, even though cargo says "could not compile".
    #[test]
    fn raw_panic_is_unsupported() {
        let e = classify_failure(fixture("raw_panic"));
        assert_eq!(e.kind(), ErrorKind::Unsupported);
        let shown = e.to_string();
        assert_no_noise(&shown);
        assert!(shown.contains("(internal error at expr_visitor.rs:862: called `Option::unwrap()` on a `None` value)"), "{}", shown);
        assert!(shown.contains("https://github.com/rustviz/rustviz/issues"));
    }

    #[test]
    fn unrecognized_failure_is_other_and_cleaned() {
        let e = classify_failure(
            "    Blocking waiting for file lock on build directory\n\
             error: could not compile `user-code` (lib)\n\n\
             Caused by:\n  process didn't exit successfully: `/x/rv-plugin-driver rustc …` (signal: 9, SIGKILL)\n\
             something else went wrong\n",
        );
        assert_eq!(e.kind(), ErrorKind::Other);
        assert_eq!(e.to_string(), "something else went wrong");
        assert_eq!(classify_failure("").kind(), ErrorKind::Other);
        assert!(!classify_failure("").to_string().is_empty());
    }

    #[test]
    fn cargo_progress_and_ansi_are_stripped() {
        let raw = "   Compiling user-code v0.1.0 (/tmp/work/user-code)\n\
                   \u{1b}[0m\u{1b}[1m\u{1b}[38;5;9merror[E0425]\u{1b}[0m: cannot find value `y` in this scope\n\
                   \x20--> src/lib.rs:1:20\n";
        match classify_failure(raw) {
            RvError::DoesNotCompile { diagnostics } => assert_eq!(
                diagnostics,
                "error[E0425]: cannot find value `y` in this scope\n --> your code:1:20"
            ),
            other => panic!("expected DoesNotCompile, got {:?}", other),
        }
    }

    #[test]
    fn crate_paths_rewritten() {
        for (input, want) in [
            (" --> src/lib.rs:5:14", " --> your code:5:14"),
            (" --> /tmp/work/user-code/src/lib.rs:5:14", " --> your code:5:14"),
            (" --> /tmp/.tmpAbC123/user-code/src/lib.rs:12:1", " --> your code:12:1"),
            (" --> ./src/lib.rs:3:9", " --> your code:3:9"),
            // Windows: rustc reports backslash paths.
            (" --> src\\lib.rs:2:18", " --> your code:2:18"),
            (" --> C:\\Users\\r\\AppData\\Local\\Temp\\.tmpAb1\\user-code\\src\\lib.rs:5:14", " --> your code:5:14"),
            (" --> C:\\rustc\\abc\\library\\core\\src\\lib.rs:1:1", " --> C:\\rustc\\abc\\library\\core\\src\\lib.rs:1:1"),
            ("::: src/lib.rs:2:4 and `src/lib.rs`", "::: your code:2:4 and `your code`"),
            ("(src/lib.rs:1:1)", "(your code:1:1)"),
            // Not the user's crate: left alone.
            (" --> /rustc/abc/library/core/src/lib.rs:1:1", " --> /rustc/abc/library/core/src/lib.rs:1:1"),
            ("see mysrc/lib.rs", "see mysrc/lib.rs"),
            ("src/lib.rsx", "src/lib.rsx"),
            ("no path here", "no path here"),
        ] {
            assert_eq!(rewrite_crate_paths(input), want, "input {:?}", input);
        }
    }

    #[test]
    fn error_kind_names_are_stable() {
        // The playground sends these to the frontend; don't rename.
        assert_eq!(ErrorKind::DoesNotCompile.as_str(), "does-not-compile");
        assert_eq!(ErrorKind::Unsupported.as_str(), "unsupported");
        assert_eq!(RvError::Timeout.kind(), ErrorKind::Timeout);
        let io: Box<dyn Error> = Box::new(std::io::Error::other("x"));
        assert_eq!(error_kind(io.as_ref()), ErrorKind::Other);
    }
}
