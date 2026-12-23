//! What every page has to do whatever it says: the same output on every run and
//! with Windows line endings, the source as it was written, the variables'
//! colours, headers and boxes that don't overlap, `// rustviz: hide`, and the
//! programs RustViz refuses, with the sentence a reader gets.
//!
//! Like the other targets here, this runs the *installed* plugin
//! (`cargo rv-plugin`).

mod common;

use common::fixtures::read_corpus;
use common::svg::attr;
use common::well_formed::{off_canvas_ys, start_tags};
use rustviz_lib::Rustviz;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};

/// A figure's timeline elements whose `data-rv-id` starts with `prefix`:
/// (id, plain tooltip, x range, y range of what they draw).
fn rv_elements(tl: &str, prefix: &str) -> Vec<(String, String, (f64, f64), (f64, f64))> {
    // The default renderer's ids name its marks. The single-source renderer
    // spells ids its own way, so there a prefix that finds nothing is read
    // as an identity (place, line, kind, effect), which both renderers share.
    let found = rv_elements_by_id(tl, prefix);
    if found.is_empty() {
        if let Some(marks) = common::marks::legacy(tl, prefix) {
            let doc = roxmltree::Document::parse(tl).unwrap();
            return marks.into_iter().map(|m| {
                let id = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(m.id.as_str()))
                    .map(common::svg::labelled_id).unwrap_or(m.id);
                (id, m.tip, m.xs, m.ys)
            }).collect();
        }
    }
    found
}

fn rv_elements_by_id(tl: &str, prefix: &str) -> Vec<(String, String, (f64, f64), (f64, f64))> {
    let doc = roxmltree::Document::parse(tl).expect("timeline svg parses");
    let plain = |t: &str| {
        let mut out = String::new();
        let mut tag = false;
        for c in t.chars() {
            match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => {} }
        }
        out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    };
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| common::svg::labelled_id(*n).starts_with(prefix)) {
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for d in n.descendants() {
            let num = |k: &str| d.attribute(k).and_then(|a| a.parse::<f64>().ok());
            xs.extend(["x1", "x2", "cx"].into_iter().filter_map(num));
            ys.extend(["y1", "y2", "cy"].into_iter().filter_map(num));
            if let Some(p) = d.attribute("points") {
                let nums: Vec<f64> = p.split([' ', ',']).filter_map(|w| w.parse().ok()).collect();
                xs.extend(nums.iter().step_by(2));
                ys.extend(nums.iter().skip(1).step_by(2));
            }
        }
        let range = |v: &[f64]| (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        let tip = n.attribute("data-tooltip-text").map(|t| plain(t)).unwrap_or_default();
        out.push((common::svg::labelled_id(n), tip, range(&xs), range(&ys)));
    }
    out
}

fn ensure_plugin_installed() {
    let ok = Command::new("cargo")
        .args(["rv-plugin", "--help"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(
        ok,
        "`cargo rv-plugin` not on PATH. Run `cargo install --path rustviz-plugin --locked` \
         (or `./setup.sh`) before `cargo test`."
    );
}

/// The plugin inherits this binary's environment. It is set here, once,
/// and every plugin run calls this first (`render_source`, or a test that
/// runs `cargo rv-plugin` itself), so no run depends on which test ran
/// before it.
fn plugin_env() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        ensure_plugin_installed();
        // The library reads RV_RUNNER on each Rustviz::new call.
        env::set_var("RV_RUNNER", "local");
        common::use_render_cache();
    });
}

/// Renders `src`: a fixture's source, an edited copy of one, or a program
/// written in the test.
fn render_source(src: &str) -> Result<Rustviz, Box<dyn std::error::Error>> {
    plugin_env();
    Rustviz::new(src)
}

/// A fresh plugin run, never served from the render cache (for the
/// determinism tests).
fn render_uncached(name: &str) -> Result<Rustviz, String> {
    let src = read_corpus(name);
    plugin_env();
    Rustviz::new_uncached(&src).map_err(|e| format!("{} failed: {}", name, e))
}

fn render_fixture(name: &str) -> Result<Rustviz, String> {
    let src = read_corpus(name);
    render_source(&src).map_err(|e| format!("{} failed: {}", name, e))
}

type RenderCell = Arc<OnceLock<Result<Arc<Rustviz>, String>>>;

/// Each fixture is rendered once per test binary, however many tests look
/// at it. (`plugin_output_is_deterministic` uses `render_uncached`.)
fn run_with_local_backend(name: &str) -> Arc<Rustviz> {
    match render_cell(name) {
        Ok(rv) => rv,
        Err(e) => panic!("{}", e),
    }
}

/// Distinct fixtures render concurrently; a second caller of the same
/// fixture waits for the first one's render.
fn render_cell(name: &str) -> Result<Arc<Rustviz>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, RenderCell>>> = OnceLock::new();
    let cell = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(name.to_string())
        .or_default()
        .clone();
    cell.get_or_init(|| render_fixture(name).map(Arc::new)).clone()
}

/// `items.iter().map(f).collect()`, with `f` run on the shared worker pool (the
/// `prerender` pattern): the results come back in `items`' order, so a
/// test that folds them asserts and reports exactly as its serial loop did.
/// The workers take the test's name, so a panic in `f` prints as the
/// test's; it is raised again here, for the first item in order that
/// panicked, once every item has run.
fn par_map<I: Sync, T: Send>(items: &[I], f: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<std::thread::Result<T>>>> = items.iter().map(|_| Mutex::new(None)).collect();
    common::workers::run(items.len(), || loop {
        let i = next.fetch_add(1, Ordering::Relaxed);
        let Some(item) = items.get(i) else { break };
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(item)));
        *slots[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    });
    slots.into_iter().map(|slot| match slot.into_inner().unwrap_or_else(|e| e.into_inner()).expect("every item ran") {
        Ok(t) => t,
        Err(payload) => std::panic::resume_unwind(payload),
    }).collect()
}

/// The timeline y of the code-panel row showing source line `src`
/// (compared with whitespace collapsed). A line's text sits 5px below its
/// timeline row.
fn code_row_y(code_svg: &str, src: &str) -> f64 {
    let rows = code_rows_y(code_svg, src);
    assert_eq!(rows.len(), 1, "code rows showing {:?}: {:?}", src, rows);
    rows[0]
}

/// `code_row_y` for a line that appears more than once, in file order.
fn code_rows_y(code_svg: &str, src: &str) -> Vec<f64> {
    let want = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let rows: Vec<f64> = start_tags(code_svg, "text")
        .into_iter()
        .filter_map(|tag| {
            let at = code_svg.find(tag)?;
            let body = &code_svg[at + tag.len()..];
            let body = &body[..body.find("</text>")?];
            let mut text = String::new();
            let mut in_tag = false;
            for ch in body.chars() {
                match ch {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    _ if !in_tag => text.push(ch),
                    _ => {}
                }
            }
            let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
            let words: Vec<&str> = text.split_whitespace().collect();
            // The first word is the line number.
            (words.len() > 1 && words[1..].join(" ") == want).then(|| attr(tag, "y")?.parse::<f64>().ok())?
        })
        .collect();
    rows.into_iter().map(|y| y - 5.0).collect()
}

/// Rows of the code panel that carry no source line number: the blank
/// rows the renderer inserts, below a line with stacked arrows, around a
/// conditional whose branches share lines, between functions.
fn unnumbered_code_rows(code: &str) -> usize {
    let mut n = 0;
    let mut rest = code;
    let open = r##"<text class="code" "##;
    let gutter = r##"<tspan class="line-number">"##;
    while let Some(i) = rest.find(open) {
        rest = &rest[i + open.len()..];
        let Some(g) = rest.find(gutter) else { break };
        let after = &rest[g + gutter.len()..];
        let end = after.find("</tspan>").unwrap_or(0);
        if after[..end].trim().is_empty() {
            n += 1;
        }
    }
    n
}

/// #419: inside an `if` / `match` arm, a line whose call takes or returns
/// a value got a blank row below it. The arm's line map counted the arrows
/// to and from the function as stacked; at the top level they aren't
/// counted (`event_line_map` holds variable-to-variable arrows only), and
/// nothing is drawn in the row. These fixtures have no other reason for a
/// blank row.
#[test]
fn arm_calls_add_no_blank_rows() {
    for name in [
        "arm_call_no_blank_row",
        "arm_call_borrow_end_no_blank_row",
        "match_arm_call_no_blank_row",
    ] {
        let rv = run_with_local_backend(name);
        let blanks = unnumbered_code_rows(&rv.code_panel_string());
        assert_eq!(blanks, 0, "{}: {} blank row(s) in the code panel", name, blanks);
    }
}

///
/// A dot shared by several events on one line (#309) lists them as
/// `• event<br>• event`; each event is returned as its own tooltip.
fn timeline_tooltips(timeline_svg: &str) -> Vec<String> {
    tooltip_lines(timeline_svg).into_iter().flatten().collect()
}

/// Every tooltip in a timeline panel, as its list of lines (one line
/// unless several events share a dot).
fn tooltip_lines(timeline_svg: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for chunk in timeline_svg.split("data-tooltip-text=\"").skip(1) {
        let raw = match chunk.find('"') {
            Some(end) => &chunk[..end],
            None => continue,
        };
        let unescaped = raw
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        let lines = unescaped
            .split("<br>")
            .map(|line| {
                let mut clean = String::with_capacity(line.len());
                let mut in_tag = false;
                for ch in line.chars() {
                    if ch == '<' { in_tag = true; continue; }
                    if ch == '>' { in_tag = false; continue; }
                    if !in_tag { clean.push(ch); }
                }
                // The tooltip is HTML (the page sets it as innerHTML), so a
                // name like `<` is an entity in it (#376): decode it as the
                // browser would.
                let clean = clean
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&nbsp;", " ")
                    .replace("&amp;", "&");
                clean.strip_prefix("• ").map(str::to_owned).unwrap_or(clean)
            })
            .collect();
        out.push(lines);
    }
    out
}

/// Snippets whose output used to depend on HashMap/HashSet iteration
/// order (#211). std's hash collections are seeded per process, so
/// each `cargo rv-plugin` run could pick a different order.
///
///   * `str_literal_copy`, `basic_deref3`, `multiple_imm_borrows`:
///     several borrows end on the same line and their return arrows
///     were drawn in a different order (and at different rows) per run.
///   * `overlapping_borrow_regions`: grouping chained borrows into
///     regions depended on set order, which changed which return
///     arrows were drawn at all.
///   * `struct_after_fn_hashes` (#231): two RAPs shared a hash, and
///     the fn line kept for that hash (which places the column labels)
///     was whichever one the HashMap visited last.
const DETERMINISM_CASES: &[&str] = &[
    "str_literal_copy",
    "basic_deref3",
    "multiple_imm_borrows",
    "overlapping_borrow_regions",
    "struct_after_fn_hashes",
];

const DETERMINISM_RUNS: usize = 6;

/// Rendering the same program twice must give the same bytes: the
/// playground and Pages caches key on the source, and byte-level
/// regression diffs need a stable baseline (#211).
#[test]
fn plugin_output_is_deterministic() {
    let mut failures = Vec::new();
    // (Every run of every case renders at once, each on its own
    // `cargo rv-plugin`; they are compared in order below.)
    let runs: Vec<(&str, usize)> = DETERMINISM_CASES.iter().flat_map(|name| (1..=DETERMINISM_RUNS).map(move |run| (*name, run))).collect();
    plugin_env(); // (here, as the first render did, not in a worker)
    let mut renders = par_map(&runs, |(name, _)| render_uncached(name)).into_iter();
    for name in DETERMINISM_CASES {
        let mut renders = renders.by_ref().take(DETERMINISM_RUNS).collect::<Vec<_>>().into_iter();
        let first = renders.next().unwrap().unwrap_or_else(|e| panic!("{}", e));
        for run in 2..=DETERMINISM_RUNS {
            let again = renders.next().unwrap().unwrap_or_else(|e| panic!("{}", e));
            if again.code_panel_string() != first.code_panel_string()
                || again.timeline_panel_string() != first.timeline_panel_string()
                || again.facts() != first.facts()
            {
                failures.push(format!("{}: run {} differs from run 1", name, run));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "plugin output changed between identical runs:\n  {}",
        failures.join("\n  ")
    );
}

/// A Windows checkout (git's `core.autocrlf`) gives the plugin `\r\n` line
/// endings. The drawing must be byte-identical to the `\n` one: rustc
/// normalizes its spans, and the code panel is built from lines.
#[test]
fn plugin_output_ignores_line_endings() {
    let mut failures = Vec::new();
    let names: Vec<&str> = DETERMINISM_CASES.iter().chain(&["approx_runtime_borrow_685", "sync_lock_resource"]).copied().collect();
    // (Both renders of every program run at once; compared in order below.)
    let runs: Vec<(&str, bool)> = names.iter().flat_map(|name| [(*name, false), (*name, true)]).collect();
    plugin_env(); // (here, as the first render did, not in a worker)
    let mut renders = par_map(&runs, |(name, crlf)| {
        let lf = read_corpus(name).replace("\r\n", "\n");
        render_source(&if *crlf { lf.replace('\n', "\r\n") } else { lf }).map_err(|e| e.to_string())
    }).into_iter();
    for name in &names {
        let a = renders.next().unwrap().unwrap_or_else(|e| panic!("{name}: {e}"));
        let b = renders.next().unwrap().unwrap_or_else(|e| panic!("{name} (CRLF): {e}"));
        if a.code_panel_string() != b.code_panel_string() || a.timeline_panel_string() != b.timeline_panel_string() {
            failures.push(name.to_string());
        }
    }
    assert!(failures.is_empty(), "\\r\\n line endings change the drawing of: {failures:?}");
}

/// The `data-rv-id`s of a figure (the ids telemetry names hovered
/// elements by, rustviz-plugin/docs/element-ids.md) are the same on
/// every render of the same program: an analysis joins hovers from
/// different learners on them. `pages.rs` checks they are
/// unique in every fixture; these cover conditionals (arms, stop bars),
/// structs, closures, references and functions.
#[test]
fn rv_ids_are_stable_across_runs() {
    let cases = [
        "rv_element_ids", "basic_if12", "basic_match2", "basic_struct",
        "closure_move_multi", "basic_mutref3", "struct_after_fn_hashes",
    ];
    let mut failures = Vec::new();
    for name in cases {
        let ids = |rv: &Rustviz| {
            let mut v = common::svg::rv_elements(&rv.code_panel_string());
            v.extend(common::svg::rv_elements(&rv.timeline_panel_string()));
            v
        };
        let first = ids(&render_uncached(name).unwrap_or_else(|e| panic!("{}", e)));
        let again = ids(&render_uncached(name).unwrap_or_else(|e| panic!("{}", e)));
        assert!(first.len() > 5, "{}: only {} elements with a data-rv-id", name, first.len());
        if first != again {
            failures.push(name);
        }
    }
    assert!(failures.is_empty(), "data-rv-id / data-rv-* changed between two renders of {:?}", failures);
}

/// Pins the `data-rv-*` attributes of a small program (fixture
/// `rv_element_ids`): the vocabulary a telemetry client relies on.
/// Changing them changes what recorded hover events mean; update
/// docs/element-ids.md (and tell whoever analyses the data) with them.
#[test]
fn rv_ids_pin_a_simple_program() {
    use common::svg::RvElement;
    let rv = run_with_local_backend("rv_element_ids");
    let timeline = common::svg::labelled_elements(&rv.timeline_panel_string());
    let code = common::svg::labelled_elements(&rv.code_panel_string());
    let el = |id: &str| -> RvElement {
        timeline.iter().chain(&code).find(|e| e.id == id).cloned()
            .unwrap_or_else(|| panic!("no element with data-rv-id {:?}; ids: {:#?}", id,
                timeline.iter().map(|e| &e.id).collect::<Vec<_>>()))
    };
    let o = |s: &str| Some(s.to_owned());
    // 6: let s = String::from("hi");
    assert_eq!(el("s@L6:dot:acquire"), RvElement {
        id: "s@L6:dot:acquire".into(), kind: "dot".into(), event: o("acquire"), state: None,
        var: o("s"), to: None, line: o("6"), line_end: None, part: None, drop: None,
    });
    assert_eq!(el("String::from>s@L6:arrow:move").kind, "arrow");
    assert_eq!(el("String::from>s@L6:fn:move").kind, "fn");
    // 7: let r = &s;  (the borrow, and r's bracket while it holds it)
    let borrow = el("s>r@L7:arrow:static_borrow");
    assert_eq!((borrow.event, borrow.var, borrow.to, borrow.line),
        (o("static_borrow"), o("s"), o("r"), o("7")));
    assert_eq!(el("s@L7:dot:borrow").event, o("borrow"));
    assert_eq!(el("r@L7:dot:acquire").var, o("r"));
    let bracket = el("r@L7-8:bracket:partial_privilege");
    assert_eq!((bracket.kind.as_str(), bracket.line, bracket.line_end), ("bracket", o("7"), o("8")));
    // 8: println!("{}", r);  r's last use, and s gets its loan back
    assert_eq!(el("r@L8:dot:borrow").event, o("borrow"));
    assert_eq!(el("s@L8:dot").event, None);
    assert_eq!(el("r>s@L8:arrow:static_die").to, o("s"));
    // 9: let t = s;  a move, not a copy
    assert_eq!(el("s>t@L9:arrow:move").event, o("move"));
    assert_eq!(el("s@L9:dot:move").event, o("move"));
    // 10: let n = takes(t);  t moves into the call; n gets a copy of the usize
    assert_eq!(el("t>takes@L10:arrow:move").to, o("takes"));
    assert_eq!(el("takes>n@L10:arrow:copy").event, o("copy"));
    // 3: takes' `s` is dropped at its `}` (the dot with the drop mark).
    // main's `s` and `t` were moved: no mark where nothing is left.
    assert_eq!(el("s@L3:dot:owner_go_out_of_scope").drop, o("true"));
    assert!(!timeline.iter().any(|e| e.id.starts_with("s@L12") || e.id.starts_with("t@L12")));
    assert_eq!(el("n@L12:dot:owner_go_out_of_scope").drop, None);
    // Column segments, headers (two columns named s: takes' and main's)
    // and code lines.
    let seg = el("s@L7-8:line:partial_privilege");
    assert_eq!((seg.kind.as_str(), seg.state, seg.line, seg.line_end),
        ("line", o("partial_privilege"), o("7"), o("8")));
    assert_eq!(el("hdr:s").kind, "header");
    let headers: Vec<_> = common::svg::rv_elements(&rv.timeline_panel_string()).into_iter()
        .filter(|e| e.kind == "header" && e.var.as_ref().is_some_and(|id| id.starts_with("s@b"))).collect();
    assert_eq!(headers.len(), 2);
    assert_ne!(headers[0].var, headers[1].var);
    assert_eq!(el("code:L9"), RvElement {
        id: "code:L9".into(), kind: "code_line".into(), event: None, state: None,
        var: None, to: None, line: o("9"), line_end: None, part: None, drop: None,
    });
    assert_eq!(code.len(), 12, "one code_line per source line");
}

/// A match arm whose body is a bare macro call used to take its line
/// range from the macro's expansion span (a line inside libstd), so
/// the binding's drop and borrow-end were drawn far below the panel.
/// `pages.rs` checks the same bound for every fixture
/// snippet; this names the regression directly.
#[test]
fn match_arm_macro_body_stays_on_canvas() {
    let rv = run_with_local_backend("match_arm_macro_body");
    let timeline = rv.timeline_panel_string();
    let off = off_canvas_ys(&timeline);
    assert!(off.is_empty(), "elements below the timeline SVG: {:?}", off);
    let code = rv.code_panel_string();
    let off = off_canvas_ys(&code);
    assert!(off.is_empty(), "elements below the code SVG: {:?}", off);
}

/// Visible text of an SVG fragment: tags stripped, the three entities the
/// plugin emits decoded.
fn svg_text(svg: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in svg.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// The code panel must show the user's source verbatim. The annotation
/// pass used `[_` / `_]` as stand-ins for `<` / `>`, so `[_` in ordinary
/// Rust became raw markup, and array literals on lines with several
/// annotations were emitted once per annotation.
#[test]
fn code_panel_shows_source_verbatim() {
    let lines = [
        "fn main() {",
        "    let x = 1;",
        "    let y = 2;",
        "    let w = [x, y];",
        "    let z: [_; 2] = w;",
        "    let s = String::from(\"[_b_] \u{E000}tspan\u{E001}\");",
        "    let t = s;",
        "    println!(\"{:?} {}\", z, t);",
        "}",
    ];
    let src = lines.join("\n") + "\n";
    let rv = render_source(&src).expect("plugin run");
    let code = rv.code_panel_string();
    let text = svg_text(&code);
    for line in &lines[..5] {
        let want = line.trim();
        assert_eq!(
            text.matches(want).count(),
            1,
            "expected {:?} exactly once in code panel text:\n{}",
            want,
            text
        );
    }
    assert!(text.contains("[_b_]"), "string literal mangled:\n{}", text);
    assert!(
        !code.contains('\u{E000}') && !code.contains('\u{E001}'),
        "marker code points leaked into output"
    );
    assert!(!code.contains("<b_]"), "user text became markup:\n{}", code);
}

/// `:::` in user source must not be taken as the plugin's panel separator
/// (#181). On the old plugin the code panel stopped at the first `:::` (the
/// comment) and the timeline panel began with the rest of that line.
#[test]
fn source_with_triple_colon_splits_correctly() {
    let rv = run_with_local_backend("triple_colon_source");
    let code = rv.code_panel_string();
    let timeline = rv.timeline_panel_string();
    assert!(
        code.trim_end().ends_with("</svg>"),
        "code panel truncated; ends with: {:?}",
        &code[code.len().saturating_sub(120)..]
    );
    assert!(
        timeline.trim_start().starts_with("<svg"),
        "timeline panel starts mid-markup: {:?}",
        timeline.chars().take(80).collect::<String>()
    );
    let text = svg_text(&code);
    for want in [
        "user's source (this comment ::: and the string below) must not be taken",
        "let s = String::from(\"a:::b\");",
        "println!(\"{}\", t);",
    ] {
        assert!(text.contains(want), "expected {:?} in code panel text:\n{}", want, text);
    }
}

/// A failing compile must surface as an error carrying rustc's diagnostic,
/// not as empty output. rustc_plugin 0.15 changed `cli_main` /
/// `driver_main` to *return* an `ExitCode`; dropping it made every failure
/// (compile errors and plugin panics alike) exit 0 with empty stdout,
/// which reached users as "Unexpected output format".
#[test]
fn compile_errors_are_reported_not_swallowed() {
    let err = render_source("fn f() {\n    let x: i32 = \"not a number\";\n}\n")
        .expect_err("a type error must not render");
    let msg = err.to_string();
    assert!(msg.contains("mismatched types"), "expected rustc's diagnostic, got:\n{}", msg);
}

/// Numeric attribute `key` of an SVG start tag (the text after `<name `).
fn num_attr(tag: &str, key: &str) -> f64 {
    let k = format!(" {}=\"", key);
    let tag = format!(" {}", tag);
    let v = &tag[tag.find(&k).unwrap_or_else(|| panic!("no {} in {}", key, tag)) + k.len()..];
    let v = &v[..v.find('"').unwrap()];
    v.parse().unwrap_or_else(|_| panic!("{}={:?} is not a number", key, v))
}

/// Struct boxes: the rounded `<rect>`s drawn in the timeline header
/// around a struct's label and its field labels, as (left, right) x.
fn struct_boxes(timeline: &str) -> Vec<(f64, f64)> {
    timeline
        .split("<rect ")
        .skip(1)
        .map(|r| &r[..r.find('>').unwrap()])
        .filter(|r| r.contains("rx=\"20\""))
        .map(|r| {
            let x = num_attr(r, "x");
            (x, x + num_attr(r, "width"))
        })
        .collect()
}

/// x of the column label whose text is exactly `label`.
fn label_x(timeline: &str, label: &str) -> f64 {
    for t in timeline.split("<text ").skip(1) {
        let (tag, rest) = t.split_once('>').unwrap();
        if tag.contains("class=\"label") && rest.split('<').next() == Some(label) {
            return num_attr(tag, "x");
        }
    }
    panic!("no column label {:?}", label)
}

/// A `String` bound by `while let Some(s)` is an owner, not a struct, so
/// it gets no struct box (#192: an empty box with width="-80").
#[test]
fn pattern_bound_string_has_no_struct_box() {
    let t = run_with_local_backend("while_let_pop_string").timeline_panel_string();
    assert_eq!(struct_boxes(&t), vec![], "while_let_pop_string: unexpected struct box");
}

/// Back-to-back structs get one box each; `a`'s box used to stretch over
/// `b`'s columns too, and `b` got none (#192).
#[test]
fn adjacent_structs_get_one_box_each() {
    // (A field has a column of its own where something happens to it alone.)
    let src = "struct P { x: String, y: String }\nfn main() {\n    let a = P { x: String::new(), y: String::new() };\n    let b = P { x: String::new(), y: String::new() };\n    \
        drop(a.x);\n    drop(a.y);\n    drop(b.x);\n    drop(b.y);\n}\n";
    let t = render_source(src).unwrap().timeline_panel_string();
    let boxes = struct_boxes(&t);
    assert_eq!(boxes.len(), 2, "struct_box_adjacent: expected a box per struct, got {:?}", boxes);
    for (b, labels) in boxes.iter().zip([["a", "a.x", "a.y"], ["b", "b.x", "b.y"]]) {
        for l in labels {
            let x = label_x(&t, l);
            assert!(b.0 < x && x < b.1, "struct_box_adjacent: {} (x={}) outside box {:?}", l, x, b);
        }
    }
    assert!(boxes[0].1 < label_x(&t, "b"), "struct_box_adjacent: a's box {:?} covers b", boxes[0]);
}

/// A struct none of whose fields has a column gets a box around its own
/// label (#192: width="-80").
#[test]
fn struct_without_field_columns_boxes_its_own_label() {
    let t = run_with_local_backend("if_let_struct_fields_unused").timeline_panel_string();
    let boxes = struct_boxes(&t);
    let x = label_x(&t, "p");
    assert!(
        boxes.len() == 1 && boxes[0].0 < x && x < boxes[0].1,
        "if_let_struct_fields_unused: expected one box around p (x={}), got {:?}",
        x,
        boxes
    );
}

/// What a match guard that then fails leaves behind starts every later
/// arm (#247), as for a let-chain's else branch, and a new reference it
/// assigns is drawn too (#603). Inside a loop's body, where the loans
/// can come back round to the guard, where they end isn't worked out:
/// that is still refused, with the guard's wording.
#[test]
fn guard_that_assigns_a_reference_in_a_loop_is_refused() {
    let src = "fn main() {\n\
               \x20   let s = String::from(\"a\");\n\
               \x20   let t = String::from(\"b\");\n\
               \x20   let mut r = &t;\n\
               \x20   for n in 0..2 {\n\
               \x20       match Some(n) {\n\
               \x20           Some(_) if { r = &s; r.len() > 3 } => println!(\"{}\", r),\n\
               \x20           _ => println!(\"{}\", r),\n\
               \x20       }\n\
               \x20   }\n\
               }\n";
    let err = render_source(src).expect_err("a guard in a loop that assigns a reference must not render");
    let msg = err.to_string();
    assert!(msg.contains("match guards that assign a new reference to a variable declared outside the guard (`r`, line 7)"),
        "expected the guard's reference-assignment refusal, got:\n{}", msg);
}

/// #1068 (cx-rv3-smallx probe; non-loop `r = q` lifted in fubatch2 and
/// pinned in `fubatch2_lane_past_a_failed_test_names_every_referent`):
/// `r = q` inside a loop's let-chain part is still refused as a clean
/// user-facing unsupported message (not a crash).
#[test]
fn let_chain_assigning_a_reference_variable_is_still_refused_1068() {
    let src = "fn main() {\n    let s = String::from(\"a\");\n    let t = String::from(\"b\");\n    let q = &s;\n    let mut r = &t;\n    for n in 0..2 {\n        if let Some(_n) = Some(n) && { r = q; r.len() > 3 } {\n            println!(\"{}\", r);\n        } else {\n            println!(\"{}\", r);\n        }\n    }\n}\n";
    let err = render_source(src).expect_err("#1068's in-loop program renders now: judge the loop-carried lanes, then pin it");
    assert_eq!(err.to_string(), "RustViz can't visualize this program yet: `if let` chains that assign a new reference to a variable \
        declared outside the condition (`r`, line 7) aren't supported yet.");
}

/// What an or-pattern arm that binds a name from different places
/// still can't draw (#565) is refused with a message that says which
/// case it is, rather than drawn as taken from the first place: a `&mut`
/// moved out of one of the places. (A binding through different
/// reference variables is drawn since #2027:
/// `or_pattern_through_reference_variables_is_drawn`.)
#[test]
fn or_pattern_binding_from_different_places_refusals() {
    for (src, what) in [
        ("fn main() {\n    let mut a = String::from(\"a\");\n    let mut b = String::from(\"b\");\n    let t = (Some(&mut a), Some(&mut b));\n    match t {\n        (Some(x), _) | (_, Some(x)) => x.push('!'),\n        _ => {}\n    }\n}\n",
         "or-patterns that bind the mutable reference `x` from different places in the value being matched"),
    ] {
        let err = render_source(src).expect_err("an or-pattern binding of this kind must not render");
        let msg = err.to_string();
        assert!(msg.contains(what), "expected the or-pattern refusal {:?}, got:\n{}", what, msg);
    }
}

/// An or-pattern nested inside another pattern (#612) is refused in a `let`
/// when the places are parts of a variable that a tuple literal moved into
/// a temporary (`let (p, (x, _) | (_, x)) = (s, u);`): what `x` doesn't
/// take of `u` is dropped with the temporary at the end of the `let`, not
/// by a drop flag at `u`'s scope end, which is what drawing `u.0` / `u.1`
/// as maybe-moved would say. The same pattern in a `match` or `if let` is
/// drawn (#627, `or_pattern_tuple_scrutinee_nested`). (A nested `ref x` is
/// no longer refused: it's drawn as a borrow, like a top-level one, #565;
/// see `or_pattern_nested_ref`.)
#[test]
fn nested_or_pattern_that_cant_be_drawn_is_refused() {
    let u = "    let s = String::from(\"s\");\n    let u = (String::from(\"b\"), String::from(\"c\"));\n";
    let temporary = "or-patterns that bind `x` from different parts of `u`, which the tuple or struct being matched moves into a temporary";
    // Only the `let` form is still refused (#439 / #445 draw what a
    // `let` leaves in its literal's temporary).
    for (src, expected) in [
        (format!("fn main() {{\n{u}    let (p, (x, _) | (_, x)) = (s, u);\n    println!(\"{{}} {{}}\", p, x);\n}}\n"),
         temporary),
    ] {
        let err = render_source(&src).expect_err("an or-pattern binding of this kind must not render");
        let msg = err.to_string();
        assert!(msg.contains(expected), "expected the or-pattern refusal for\n{}\ngot:\n{}", src, msg);
    }
}

/// The `if` counterpart of `guard_that_assigns_a_reference_in_a_loop_is_refused`
/// (#198, #281, #603): the lasting effects of a let-chain's condition
/// that the else branch still can't be drawn with are refused, rather
/// than drawn in the if branch only: `r = &s` in a loop's body. (A
/// call's result, `r = first(&v)`, and references with several lenders
/// are drawn since #1068; a new reference copied from another one,
/// `r = q`, since fubatch2: `fubatch2_lane_past_a_failed_test_names_every_referent`.)
#[test]
fn if_let_chain_lasting_effects_still_refused() {
    let cases = [
        ("fn main() {\n\
          \x20   let s = String::from(\"a\");\n\
          \x20   let t = String::from(\"b\");\n\
          \x20   let mut r = &t;\n\
          \x20   for n in 0..2 {\n\
          \x20       if let Some(_n) = Some(n) && { r = &s; r.len() > 3 } {\n\
          \x20           println!(\"{}\", r);\n\
          \x20       } else {\n\
          \x20           println!(\"{}\", r);\n\
          \x20       }\n\
          \x20   }\n\
          }\n",
         "`if let` chains that assign a new reference to a variable declared outside the condition (`r`, line 6)"),
    ];
    for (src, want) in cases {
        let err = render_source(src).expect_err("a let-chain with this lasting effect must not render");
        let msg = err.to_string();
        assert!(msg.contains(want), "expected {:?}, got:\n{}", want, msg);
    }
}

/// Column header labels in one row as (x, visible text), left to right.
/// A reference column's label is `r|*r` (the `|` sits in a `<tspan>`).
fn header_labels(timeline: &str) -> Vec<(f64, f64, String)> {
    let mut out = Vec::new();
    for t in timeline.split("<text ").skip(1) {
        let (tag, rest) = t.split_once('>').unwrap();
        if !tag.contains("class=\"label") {
            continue;
        }
        let body = &rest[..rest.find("</text>").unwrap()];
        let mut text = String::new();
        let mut in_tag = false;
        for c in body.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => text.push(c),
                _ => {}
            }
        }
        out.push((num_attr(tag, "x"), num_attr(tag, "y"), text));
    }
    out.sort_by(|a, b| (a.1, a.0).partial_cmp(&(b.1, b.0)).unwrap());
    out
}

/// Neighbouring header labels don't overlap, and the last one fits in the
/// panel. Labels are centred, monospace at 14px (about 8.4px a glyph).
/// `h.e.part|*h.e.part` used to run into `h.e.n` (#361).
#[test]
fn long_header_labels_do_not_overlap() {
    const GLYPH: f64 = 8.4;
    for name in ["long_ref_field_label", "long_ref_label_then_short"] {
        let t = run_with_local_backend(name).timeline_panel_string();
        let labels = header_labels(&t);
        for w in labels.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if a.1 != b.1 {
                continue;
            }
            let a_right = a.0 + a.2.chars().count() as f64 * GLYPH / 2.0;
            let b_left = b.0 - b.2.chars().count() as f64 * GLYPH / 2.0;
            assert!(
                a_right < b_left,
                "{}: label {:?} (x={}) overlaps {:?} (x={})",
                name, a.2, a.0, b.2, b.0
            );
        }
        let svg_tag = &t[t.find("<svg").unwrap() + 4..];
        let width: f64 = {
            let k = " width=\"";
            let v = &svg_tag[svg_tag.find(k).unwrap() + k.len()..];
            v[..v.find('"').unwrap()].trim_end_matches("px").parse().unwrap()
        };
        let last = labels.iter().map(|l| l.0 + l.2.chars().count() as f64 * GLYPH / 2.0).fold(0.0, f64::max);
        assert!(last <= width, "{}: rightmost label ends at {} past the panel width {}", name, last, width);
    }
}

/// A struct box contains every header label of its own columns, and no
/// label outside the struct touches it (#477). The box used to span a
/// fixed 20px / 40px around the first / last column, so a long last
/// member (`self.samples`) stuck out on the right.
#[test]
fn struct_box_contains_long_member_labels() {
    const GLYPH: f64 = 8.4;
    for name in ["struct_box_long_last_label", "struct_box_long_owner_label"] {
        let t = run_with_local_backend(name).timeline_panel_string();
        let labels = header_labels(&t);
        let mut checked = 0;
        for r in t.split("<rect ").skip(1).map(|r| &r[..r.find('>').unwrap()]).filter(|r| r.contains("rx=\"20\"")) {
            let (left, y) = (num_attr(r, "x"), num_attr(r, "y"));
            let right = left + num_attr(r, "width");
            for (x, ly, text) in labels.iter().filter(|l| l.1 == y + 20.0) {
                let half = text.chars().count() as f64 * GLYPH / 2.0;
                if left < *x && *x < right {
                    // inside the box: the whole label must be
                    assert!(left <= x - half && x + half <= right,
                        "{}: label {:?} (x={}, y={}) sticks out of box {}..{}", name, text, x, ly, left, right);
                    checked += 1;
                } else {
                    // outside the box: must not overlap it
                    assert!(x + half <= left || right <= x - half,
                        "{}: label {:?} (x={}) collides with box {}..{}", name, text, x, left, right);
                }
            }
        }
        assert!(checked >= 2, "{}: expected labels inside a struct box", name);
    }
}

/// Every tooltip attribute is escaped: no bare `<`, and every `&` starts
/// an entity. An operator named `&` or `<` used to be written raw, and
/// the timeline SVG was not valid XML (#376); prose quoting `&&` did the
/// same (#1049).
#[test]
fn tooltip_attributes_are_escaped() {
    for name in ["operator_name_escaped", "comparison_operand_borrows", "xml_operand_tooltip_1049", "edition2024/temporary_let_chain_scrutinee"] {
        let t = run_with_local_backend(name).timeline_panel_string();
        for chunk in t.split("data-tooltip-text=\"").skip(1) {
            let raw = &chunk[..chunk.find('"').unwrap()];
            assert!(!raw.contains('<'), "{}: bare '<' in tooltip attribute {:?}", name, raw);
            for (i, _) in raw.match_indices('&') {
                let rest = &raw[i..];
                assert!(
                    ["&lt;", "&gt;", "&quot;", "&amp;", "&#"].iter().any(|e| rest.starts_with(e)),
                    "{}: bare '&' in tooltip attribute {:?}", name, raw
                );
            }
        }
    }
}

/// #308: a numbered column header names the variable several times
/// (`b₂ shadows b: it is a new variable named b ...`). The playground's
/// helpers.js used to re-split the tooltip HTML on spaces to wrap it and
/// cut inside the `<span style="...monospace !important;">` wrappers, so
/// the second occurrence leaked markup. The plugin's text is pinned here
/// (every header reads as the expected plain string, and the raw
/// attribute is nothing but well-formed name spans); the JS is pinned by
/// `tooltip_wrapping_is_css_not_word_splitting`.
#[test]
fn numbered_headers_are_clean_markup() {
    let rv = run_with_local_backend("shadow_header_names");
    let timeline = rv.timeline_panel_string();
    let tooltips = timeline_tooltips(&timeline);
    for v in ["s", "n", "e", "a", "i", "b"] {
        let want = format!(
            "{v}₂, immutable. {v}₂ shadows {v}: it is a new variable named {v}, declared on line {line}",
            line = match v { "s" => 7, "n" => 9, "e" => 11, "a" => 13, "i" => 15, _ => 17 },
        );
        assert!(tooltips.contains(&want), "missing header {:?} in {:#?}", want, tooltips);
        let old = format!("{want}. While {v}₂ is in scope the name {v} refers to {v}₂, but {v} still exists until its own scope ends");
        assert!(!tooltips.contains(&old), "old long header still present: {:?}", old);
        assert!(!tooltips.iter().any(|t| t.contains(&format!("While {v}₂ is in scope"))), "trailing sentence in {:#?}", tooltips);
    }
    // Raw attributes: remove each well-formed name span (as the plugin
    // writes it, entity-escaped) and nothing of the markup may remain.
    let span_open = "&lt;span style=&quot;font-family: 'Source Code Pro',";
    for chunk in timeline.split("data-tooltip-text=\"").skip(1) {
        let raw = &chunk[..chunk.find('"').unwrap()];
        let mut rest = raw.to_string();
        while let Some(i) = rest.find(span_open) {
            let close = rest[i..].find("&lt;/span&gt;").expect("unclosed span") + i + "&lt;/span&gt;".len();
            let open_end = rest[i..].find("&gt;").unwrap() + i + 4;
            let name = &rest[open_end..close - "&lt;/span&gt;".len()];
            assert!(!name.contains("&lt;") && !name.contains("&quot;") && !name.contains("span"),
                "name span holds markup: {:?}", raw);
            rest.replace_range(i..close, "");
        }
        // (a dot shared by several events joins them with `<br>`)
        let rest = rest.replace("&lt;br&gt;", "");
        for leak in ["monospace", "!important", "&quot;", "&lt;", "&gt;", "style="] {
            assert!(!rest.contains(leak), "{:?} leaks outside a name span in {:?}", leak, raw);
        }
    }
}

/// helpers.js (and the playground's copy) must wrap
/// tooltips with CSS. The old
/// `breakText` split the tooltip's HTML on spaces and cut through name
/// spans, leaking `monospace !important;">` into long tooltips.
#[test]
fn tooltip_wrapping_is_css_not_word_splitting() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    for rel in [
        "rustviz-lib/src/helpers.js",
        "playground/frontend/public/ex-assets/helpers.js",
    ] {
        let js = fs::read_to_string(root.join(rel)).unwrap();
        assert!(!js.contains("breakText("), "{} still word-splits tooltip HTML", rel);
        assert!(js.contains("overflow-wrap"), "{} doesn't wrap tooltips in CSS", rel);
    }
}

/// The playground serves its own copy of the telemetry client; it must be
/// the one mdbook-rustviz embeds (`rustviz_lib::TELEMETRY_JS`). Neither
/// helpers.js nor the CLI's HTML may load it: telemetry is off unless a
/// page is configured with an endpoint.
#[test]
fn telemetry_client_copies_match_and_are_opt_in() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let pg = fs::read_to_string(root.join("playground/frontend/public/ex-assets/rv-telemetry.js")).unwrap();
    assert!(
        pg == rustviz_lib::TELEMETRY_JS,
        "playground/frontend/public/ex-assets/rv-telemetry.js differs from rustviz-lib/src/rv-telemetry.js; copy it over"
    );
    // without an endpoint the script returns before defining anything
    assert!(pg.contains("if (!userCfg || typeof userCfg.endpoint !== 'string' || !userCfg.endpoint) return;"));
    assert!(!rustviz_lib::HELPERS_JS.contains("RV_TELEMETRY_CONFIG"));
    for bad in ["gtag", "googletagmanager", "document.cookie"] {
        assert!(!pg.contains(bad), "rv-telemetry.js mentions {}", bad);
    }
}

/// #814: `// rustviz: hide` on a struct, enum, impl or `use` line (and on a
/// `#[derive]` line above an item) removes the whole item from the code
/// panel, like a hidden fn. Main stripped the marker text and hid nothing.
/// The rest of the program still renders: the struct's instance `g` and its
/// `s` field keep their tooltips.
#[test]
fn hide_marker_hides_struct_enum_impl_use() {
    let rv = run_with_local_backend("hide_items_814");
    let (code, timeline) = (rv.code_panel_string(), rv.timeline_panel_string());
    for gone in ["struct Greeter", "enum Mood", "impl Greeter", "use std::fmt::Write", "derive", "Sad", "rustviz"] {
        assert!(!code.contains(gone), "`{}` should be hidden from the code panel:\n{}", gone, code);
    }
    assert!(code.contains("fn") && code.contains("main") && code.contains("Ferris"), "main must stay:\n{}", code);
    assert!(timeline.contains("g.s"), "g.s's column must survive:\n{}", timeline);
}

/// #814: a `hide` marker that hides nothing (here on a `let`) is not an
/// error and changes nothing in the code panel apart from the stripped
/// marker.
#[test]
fn misplaced_hide_marker_keeps_the_line() {
    let rv = run_with_local_backend("hide_misplaced_814");
    let code = rv.code_panel_string();
    assert!(code.contains("hi") && !code.contains("rustviz"), "{}", code);
}

/// #817: the variables inside the arguments of `assert!` and its
/// relatives are highlighted in the code panel (a `data-hash` span, which
/// is also their hover target), like the arguments of a plain call. The
/// macro's own name and the generated panic code are not.
#[test]
fn assert_macro_arguments_are_coloured_in_the_code_panel() {
    let rv = run_with_local_backend("assert_macro_args_817");
    let code = rv.code_panel_string();
    let rows: Vec<&str> = code.split("</text>").collect();
    let row_of = |src: &str| -> &str {
        let hits: Vec<&&str> = rows.iter().filter(|r| svg_text(r).contains(src)).collect();
        assert_eq!(hits.len(), 1, "code rows containing {:?}: {}", src, hits.len());
        hits[0]
    };
    let coloured = |row: &str, var: &str| {
        let needle = format!(">{var}</tspan>");
        row.match_indices(&needle).any(|(i, _)| row[..i].rfind("<tspan").is_some_and(|t| row[t..i].contains("data-hash=")))
    };
    for (line, vars) in [
        ("    assert!(", &["r1", "r2"][..]),
        ("    assert_eq!(", &["r1", "r2"]),
        ("    assert_ne!(", &["r1"]),
        ("    debug_assert!(", &["r1", "r2"]),
        ("    debug_assert_eq!(", &["r1", "r2"]),
        ("    debug_assert_ne!(", &["r2"]),
    ] {
        let row = row_of(line);
        for v in vars {
            assert!(coloured(row, v), "{v} in `{line}...` has no code-panel colouring: {row}");
        }
    }
}

/// #824: the variables inside the arguments of `println!`, `format!`,
/// `write!` and the other formatting macros are highlighted in the code
/// panel (and so are hover targets), like the arguments of a plain call.
#[test]
fn format_macro_arguments_are_coloured_in_the_code_panel() {
    let rv = run_with_local_backend("fmt_macro_args_824");
    let code = rv.code_panel_string();
    let rows: Vec<&str> = code.split("</text>").collect();
    let row_of = |src: &str| -> &str {
        // `println!("{t}")` (an implicit capture) is not a row under test.
        let hits: Vec<&&str> = rows.iter().filter(|r| {
            // (`    println!(` is the row with that indent, not a deeper one.)
            let text = svg_text(r);
            let code = text.trim_start().trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix("  ").unwrap_or("");
            (if src.starts_with(' ') { code.starts_with(src) } else { code.contains(src) }) && !text.contains("{t}")
        }).collect();
        assert_eq!(hits.len(), 1, "code rows containing {:?}: {}", src, hits.len());
        hits[0]
    };
    let coloured = |row: &str, var: &str| {
        let needle = format!(">{var}</tspan>");
        row.match_indices(&needle).any(|(i, _)| row[..i].rfind("<tspan").is_some_and(|t| row[t..i].contains("data-hash=")))
    };
    for (line, vars) in [
        ("    println!(", &["r1"][..]),
        ("    print!(", &["r1", "r2"]),
        ("    eprintln!(", &["r2"]),
        ("    eprint!(", &["r1"]),
        ("= format!(", &["r1", "r2"]),
        ("    write!(", &["out", "r1"]),
        ("    writeln!(", &["out", "r2"]),
        ("        panic!(", &["r1"]),
    ] {
        let row = row_of(line);
        for v in vars {
            assert!(coloured(row, v), "{v} in `{line}...` has no code-panel colouring: {row}");
        }
    }
    // The implicit capture `{t}` is inside the format string: no
    // highlight is nested in the string's span (the markup stays
    // well-formed), and the explicit arguments elsewhere are unaffected.
    for r in &rows {
        assert_eq!(r.matches("<tspan").count(), r.matches("</tspan>").count(), "unbalanced markup: {r}");
    }
}

/// #1260: the column headers of a fn after a conditional whose arms insert
/// rows (stacked arrows; #1187's rows of their own) sit one row above its
/// signature, like every other fn's. They sat a row higher per inserted
/// row, over the previous fn's code.
#[test]
fn headers_after_arms_that_insert_rows_sit_above_their_fn() {
    for (name, fns) in [
        ("one_line_arm_rows_1187", &[
            "fn two_and_one(c: bool, f: String, g: String, h: String) {",
            "fn one_and_two(c: bool, f: String, h: String, k: String) {",
            "fn three_arms(n: u8, f: String, g: String, h: String, k: String, x: String, y: String) {",
            "fn swap(s: String, t: String) {",
        ][..]),
        ("return_in_match_arm", &["fn main() {"]),
    ] {
        let rv = run_with_local_backend(name);
        let (code, tl) = (rv.code_panel_string(), rv.timeline_panel_string());
        let header_ys: Vec<f64> = start_tags(&tl, "text").into_iter()
            .filter(|t| t.contains("data-rv-id=\"hdr:"))
            .filter_map(|t| attr(t, "y")?.parse().ok())
            .collect();
        for f in fns {
            let sig = code_row_y(&code, f);
            assert!(header_ys.iter().any(|&y| (sig - 30.0 - y).abs() < 0.5),
                "{}: no header one row above `{}` (y={}): {:?}", name, f, sig, header_ys);
        }
    }
}

/// Each source row of a code panel as (line number, the text it shows,
/// the names wrapped in a hover-highlight span): gutter and markup
/// removed, entities decoded.
fn code_panel_rows(code_svg: &str) -> Vec<(usize, String, Vec<String>)> {
    let decode = |t: &str| t.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    start_tags(code_svg, "text")
        .into_iter()
        .filter_map(|tag| {
            let line: usize = attr(tag, "data-rv-line")?.parse().ok()?;
            let at = code_svg.find(tag)?;
            let body = &code_svg[at + tag.len() + 1..];
            let body = &body[..body.find("</text>")?];
            // The gutter (`<tspan class="line-number">12  </tspan>`) and
            // the space the template puts after the line.
            let body = &body[body.find("</tspan>")? + "</tspan>".len()..];
            let body = body.strip_suffix(' ')?;
            let mut text = String::new();
            let mut in_tag = false;
            for ch in body.chars() {
                match ch {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    _ if !in_tag => text.push(ch),
                    _ => {}
                }
            }
            let names = body.match_indices("data-hash=\"")
                .filter_map(|(i, _)| {
                    let rest = &body[i..];
                    let inner = &rest[rest.find('>')? + 1..];
                    Some(decode(&inner[..inner.find("</tspan>")?]))
                })
                .collect();
            Some((line, decode(&text), names))
        })
        .collect()
}

/// #1160: rustc's display columns (a tab counts 4, `é` 1, `名` 2) were
/// used as byte offsets into the line: a tab-indented line came out
/// garbled (`let s = String::from("hi");String::fromi");`) with its names
/// highlighted on the wrong characters, and a non-ASCII identifier
/// panicked. Every row must show the source as written (a tab as spaces
/// up to the next 4-column stop: SVG text draws a tab as one space), and
/// each name must be the exact text of its highlight span.
#[test]
fn code_panel_shows_tabs_and_non_ascii_text_as_written() {
    fn expand_tabs(line: &str) -> String {
        let mut out = String::new();
        let mut col = 0;
        for c in line.chars() {
            if c == '\t' {
                let n = 4 - col % 4;
                out.push_str(&" ".repeat(n));
                col += n;
            } else {
                out.push(c);
                // The fixtures' wide characters (`名前`, `日本語`, `🦀`) come
                // after their lines' last tab, so this needn't count them.
                col += 1;
            }
        }
        out
    }
    let cases: &[(&str, &[(usize, &[&str])])] = &[
        ("code_panel_tabs_1160", &[
            (4, &["s", "String::from"]),
            (5, &["t", "s"]),
            (7, &["u", "t"]),
            (8, &["u"]),
        ]),
        ("non_ascii_names_1160", &[
            (4, &["größe"]),
            (5, &["Grün", "Blau"]),
            (6, &["länge", "s", "s", "len"]),
            (8, &["café", "String::from", "t", "café"]),
            (10, &["t", "p", "größe"]),
            (11, &["n", "länge", "t"]),
            (12, &["名前", "String::from", "r", "名前"]),
        ]),
    ];
    for &(name, names) in cases {
        let rv = run_with_local_backend(name);
        let rows = code_panel_rows(&rv.code_panel_string());
        let src = read_corpus(name);
        let want: Vec<String> = src.lines().map(expand_tabs).collect();
        let shown: Vec<String> = rows.iter().map(|(_, t, _)| t.clone()).collect();
        assert_eq!(shown, want, "{name}: the code panel must show the source as written");
        for &(line, expect) in names {
            let (_, _, got) = rows.iter().find(|(l, _, _)| *l == line).unwrap_or_else(|| panic!("{name}: no row {line}"));
            // (V2 also highlights the macro's name on its call.)
            let got: Vec<&str> = got.iter().map(|n| n.as_ref()).filter(|n| *n != "println!").collect();
            assert_eq!(got, expect, "{name}: highlighted names on line {line}");
        }
    }
}

/// #1189 and #1190 (`code_panel_colours_1189_1190`): every variable written
/// on these rows is coloured in the code panel with its own column's colour
/// (its `data-hash`), and a field name with its field column's: in
/// destructuring lets, array literals, `arr[i]`, closure bodies, a call of
/// a closure variable, a cast, a match guard, a method call's receiver that
/// is a call, let-else; `a` in `q.a` and in `P { a: s }` building p. Main
/// left them plain, and gave field names a colour of their own that no
/// column has.
#[test]
fn code_panel_colours_every_variable_with_its_columns_colour() {
    let rv = run_with_local_backend("code_panel_colours_1189_1190");
    let (code, tl) = (rv.code_panel_string(), rv.timeline_panel_string());
    let plain = |s: &str| -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for c in s.chars() {
            match c { '<' => in_tag = true, '>' => in_tag = false, _ if !in_tag => out.push(c), _ => {} }
        }
        out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    };
    let rows: Vec<&str> = code.split("</text>").collect();
    let row_of = |src: &str| -> &str {
        let hits: Vec<&&str> = rows.iter().filter(|r| plain(r).contains(src)).collect();
        assert_eq!(hits.len(), 1, "code rows containing {:?}: {}", src, hits.len());
        hits[0]
    };
    let column_hash = |var: &str| -> String {
        let tag = start_tags(&tl, "text").into_iter().find(|t|
            attr(t, "data-rv-kind") == Some("header") && attr(t, "data-rv-label").or_else(|| attr(t, "data-rv-var")) == Some(var))
            .unwrap_or_else(|| panic!("no column header for {}", var));
        attr(tag, "data-hash").unwrap().to_owned()
    };
    let token_hashes = |row: &str, word: &str| -> Vec<String> {
        let needle = format!(">{}</tspan>", word);
        row.match_indices(&needle)
            .filter_map(|(i, _)| row[..i].rfind("<tspan").map(|t| &row[t..i]))
            .filter_map(|t| attr(t, "data-hash").map(str::to_owned))
            .collect()
    };
    for (line, words) in [
        ("let (s, t) = (x, y);", &[("s", "s"), ("t", "t"), ("x", "x"), ("y", "y")][..]),
        ("let p = P { a: s, b: t };", &[("a", "p.a"), ("b", "p.b"), ("s", "s"), ("t", "t")]),
        ("let P { a, b } = p;", &[("a", "a"), ("b", "b"), ("p", "p")]),
        ("let arr = [a, b];", &[("a", "a"), ("b", "b")]),
        ("let first = &arr[0];", &[("arr", "arr")]),
        ("first.len() + k", &[("first", "first")]),
        ("let n = f(1) as u64;", &[("f", "f")]),
        ("let x = q.a;", &[("a", "q.a")]),
        ("let y = q.b;", &[("b", "q.b")]),
        ("Some(n) if n > lim", &[("lim", "lim")]),
        ("try_from(v)", &[("v", "v")]),
        ("let Some(m) = o else", &[("o", "o")]),
    ] {
        let row = row_of(line);
        for (word, col) in words {
            let want = column_hash(col);
            assert!(token_hashes(row, word).contains(&want),
                "`{}` in `{}` isn't coloured as column {} (data-hash {}): {:?}", word, line, col, want, token_hashes(row, word));
        }
    }
}

/// #1313: a `// rustviz: skip` variable has no column, so the code panel
/// leaves it plain, wherever it is written (its `let`, a tuple pattern,
/// an `if` condition, a method receiver, a closure body, a call argument).
/// Main coloured it with a colour that no column has. Variables with a
/// column (`s`, `r1`, `p`) stay coloured.
#[test]
fn skipped_variables_are_not_coloured_in_the_code_panel() {
    let rv = run_with_local_backend("skipped_var_uncoloured_1313");
    let code = rv.code_panel_string();
    let coloured = |word: &str| -> usize {
        let needle = format!(">{}</tspan>", word);
        code.match_indices(&needle)
            .filter(|(i, _)| code[..*i].rfind("<tspan").is_some_and(|t| code[t..*i].contains("data-hash=")))
            .count()
    };
    for var in ["q", "cond", "n", "u", "v"] {
        assert_eq!(coloured(var), 0, "skipped `{var}` is coloured in the code panel");
    }
    for var in ["s", "r1", "p", "c"] {
        assert!(coloured(var) > 0, "`{var}` has a column but is not coloured");
    }
}

/// #1364 (`temp_ref_ends_one_row_1364`): the ends of borrows whose lender
/// has no column (`&compute()`, a string literal) are drawn on their
/// line's row, so no empty rows go below it: the next line is one row
/// down. Three such ends inserted two empty rows, two one.
#[test]
fn borrow_ends_with_no_lender_column_add_no_rows() {
    let rv = run_with_local_backend("temp_ref_ends_one_row_1364");
    let code = rv.code_panel_string();
    for (line, next) in [
        ("println!(\"{} {} {}\", r, m, q);", "let v = 1;"),
        ("println!(\"{} {}\", a, b);", "let v = 2;"),
    ] {
        let (a, b) = (code_row_y(&code, line), code_row_y(&code, next));
        assert_eq!(b - a, 30.0, "{:?} at y={} and {:?} at y={}: empty rows between", line, a, next, b);
    }
}

/// #1631: the code panel shows `String::from_utf8_lossy(..)` and
/// `String::from_utf8(..)` as written; the former was shown as
/// `String::from(..)`, which doesn't compile.
#[test]
fn code_panel_names_from_utf8_1631() {
    let code = run_with_local_backend("string_from_utf8_names_1631").code_panel_string();
    for shown in ["String::from_utf8_lossy</tspan>(", "String::from_utf8</tspan>(", "std::string::String::from_utf8_lossy</tspan>("] {
        assert!(code.contains(shown), "code panel lost {shown}:\n{code}");
    }
    assert!(!code.contains("{{root}}"), "path root shown: {code}");
    // Only `w`'s `String::from(..)` is shown by that name.
    assert_eq!(code.matches(">String::from</tspan>(").count(), 1, "{code}");
}

/// cx-rv3-bk1: the Book pass's wrong items (book-pass-intK.md W1-W6) and
/// their sibling contexts (`bk1_book_pass`), one test each. Each
/// `must_not_contain` is the false text intK drew; each was checked against
/// rustc (the report's probes: E0506/E0382 witnesses, MIR StorageDead and
/// drops). Each fails on intK's plugin.
fn bk1_book(name: &str) -> String { run_with_local_backend(&format!("book/{name}")).timeline_panel_string() }

fn bk1_fixture() -> String { run_with_local_backend("bk1_book_pass").timeline_panel_string() }

#[test]
fn single_bk1_margin_diamonds_themed() {
    let fx = bk1_fixture();
    // Margin diamonds took the theme's text colour (black is invisible on
    // the dark themes). D44 (vis2): single draws no margin glyphs at all;
    // what a diamond said is on a mark of its row (the `for` loop's receipt
    // on v's dot).
    let svg = bk1_book("c8_15_vec_for_by_value");
    for svg in [&fx, &svg] {
        assert!(!svg.contains("◆"));
    }
    // (bkfix 4: the receipt once, as the move it is.)
}

#[test]
fn simultaneous_maps_share_the_worker_cap() {
    // Exercise nested maps too. A permit-holding worker must not wait
    // for another permit when the budget is exhausted.
    let Ok(value) = std::env::var("RV_TEST_WORKERS") else {
        return;
    };
    let Ok(n) = value.parse::<usize>() else {
        return;
    };
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                let values = par_map(&[1, 2, 3, 4], |i| {
                    par_map(&[10, 20], |j| {
                        peak.fetch_max(active.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        active.fetch_sub(1, Ordering::SeqCst);
                        i + j
                    })
                });
                assert_eq!(values[2], [13, 23]);
            });
        }
    });
    let peak = peak.load(Ordering::SeqCst);
    eprintln!("RV_TEST_WORKERS={n}, peak active {peak}");
    assert!(peak > 0 && peak <= n.max(1));
}
