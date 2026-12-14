//! The shapes corpus (`rustviz-plugin/tests/shapes/*.rs`): Book-style
//! programs, one program shape each, that the fixture corpus lacked when a
//! review found false text or a crash in them (crtri, ver13, ver13b). It is
//! the safety net of the 2.2 structural rounds: every round's identity gate
//! (`scripts/probe-diff.sh`, which renders `tests/*/*.rs`) covers it, and
//! these tests run in CI with the corpus tests.
//!
//! Each program starts with two comment lines: `// shape: <class>: <what>.`
//! and `// Found by <review> (<probe>)[; class <ids>].`
//!
//! Tests:
//! - `shapes_render_cleanly`: every program renders (no plugin panic, no
//!   "internal error"), both panels are well-formed SVG with valid
//!   `data-rv-*` ids, no tooltip is empty, and no tooltip leaks an internal
//!   name (`{closure@`, `.rs:`, `%N`, a MIR `_N` temporary the program doesn't
//!   declare, `Anonymous`, `<capN>`). A program in `KNOWN_REFUSALS` must
//!   still be refused with its message.
//! - `shapes_expected_tooltips`: `SHAPE_TOOLTIPS` pins. `must_not_contain`
//!   holds the false text a review found (and the plugin no longer prints);
//!   `must_contain` holds true facts, each checked against Rust semantics.
//! - `shapes_known_wrong_still_printed`: `KNOWN_WRONG` lists false text the
//!   plugin still prints here, with the issue or round that fixes it. It is
//!   not a skip: the entry fails once the text is gone, so the round that
//!   fixes it moves it into `SHAPE_TOOLTIPS`' `must_not_contain`.
//!
//! The render-time budget for the long programs is `render_budget.rs`, a
//! separate test binary so nothing else renders while it measures.
//!
//! Like `corpus.rs`, these run the installed plugin (`RV_RUNNER=local`, so
//! `cargo install --locked --path rustviz-plugin` first).

mod common;

use rustviz_lib::Rustviz;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

fn shapes_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("rustviz-plugin").join("tests").join("shapes")
}

/// Stems of every shapes program, sorted.
fn all_shapes() -> Vec<String> {
    let dir = shapes_dir();
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {dir:?}: {e}"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn source(name: &str) -> String {
    let path = shapes_dir().join(format!("{name}.rs"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path:?}: {e}"))
}

/// A program the plugin refuses on purpose ("rustviz: unsupported: …"),
/// with a fragment of its message and the `limitation` issue.
struct KnownRefusal {
    name: &'static str,
    message: &'static str,
    issue: u32,
}

const KNOWN_REFUSALS: &[KnownRefusal] = &[
    KnownRefusal {
        name: "cr_p09_user_macro",
        message: "user-defined macros that use a variable (`s`, line 8) aren't supported yet",
        issue: 137,
    },
    // Walkthrough item 8: `take`'s body (s, moved in and dropped there) is
    // never drawn, and no variable of a drawn body holds its future, so
    // nothing said so. (`run`'s future is f's, whose dot says its body
    // isn't drawn.)
    KnownRefusal {
        name: "cr_p06_async",
        message: "async functions aren't supported yet (RustViz doesn't draw the body of `take`, which runs when the future it returns is polled)",
        issue: 135,
    },
];

/// Tooltip pins. `must_contain`: some tooltip line contains the text.
/// `must_not_contain`: as in `corpus.rs`, a substring of any line, unless it
/// starts with `=` (a whole line) or `^` (the start of a line).
struct ShapeExpect {
    name: &'static str,
    must_contain: &'static [&'static str],
    must_not_contain: &'static [&'static str],
}

const SHAPE_TOOLTIPS: &[ShapeExpect] = &[
    // CR74 (crtri): the last element was "element 1 from the end", which
    // reads as the second-to-last. `[a, mid @ .., z]` binds z to the last
    // element and `[.., p, q]` binds p to the second-to-last.
    ShapeExpect {
        name: "cr_n17_slice_rest",
        must_contain: &["z is a shared reference to the caller's value (initially the last element of *v)"],
        must_not_contain: &["element 1 from the end"],
    },
    ShapeExpect {
        name: "cr_n17b_slice_letelse",
        must_contain: &[
            "p is a shared reference to the caller's value (initially the second-to-last element of *v)",
            "q is a shared reference to the caller's value (initially the last element of *v)",
        ],
        must_not_contain: &["element 1 from the end", "element 2 from the end"],
    },
    ShapeExpect {
        name: "v13_s27_slice_pattern_first_last",
        must_contain: &["last is a shared reference to the caller's value (initially the last element of *v)"],
        must_not_contain: &["element 1 from the end"],
    },
    // CR16 (crtri): a string-literal arm compares with `eq` inside the
    // compiler's match lowering; no call receives anything the student wrote.
    ShapeExpect {
        name: "cr_p01_strlit_arm",
        // (d46r1, maintainer 12-12: the slice as_str returns has no column;
        // the sentence moved off s's L6 dot to as_str's own call icon on L5,
        // s@L5:call, so it names its line.)
        must_contain: &["At L6: the string slice returned by s.as_str is compared with the string literal in the pattern"],
        must_not_contain: &["eq receives a shared reference"],
    },
    // CR12 (crtri, ver13): a two-phase borrow only reserves v until the call
    // starts, so `v.len()` / `v[1]` / `s.clone()` / `m.len()` in the
    // arguments still read it. "can't be used while the borrow is live" from
    // the start of the reservation was false. (v13_s05's `v.push(total)` at
    // L8 is an ordinary mutable borrow, so its sentence is not pinned.)
    ShapeExpect {
        name: "cr_p04_twophase",
        must_contain: &["until that call starts, v can still be read (as len does here)"],
        must_not_contain: &[
            "v's resource is mutably borrowed by push; v can't be used",
            "The borrow checker keeps v borrowed while push is in use",
            "r points to is mutably borrowed by push through r; r can't be used",
            "The borrow checker keeps r borrowed while push is in use",
        ],
    },
    ShapeExpect {
        name: "v13_s05_twophase_vec",
        must_contain: &["until that call starts, v can still be read (as the indexing v[1] does here)"],
        must_not_contain: &["mutably borrowed by insert; v can't be used", "The borrow checker keeps v borrowed while insert is in use"],
    },
    ShapeExpect {
        name: "v13_s06_twophase_string",
        must_contain: &["until that call starts, s can still be read (as clone does here)"],
        must_not_contain: &["mutably borrowed by push_str; s can't be used", "mutably borrowed by truncate; s can't be used"],
    },
    ShapeExpect {
        name: "v13_s40_two_phase_hashmap",
        must_contain: &["until that call starts, m can still be read (as len and the indexing m[&0] do here)"],
        must_not_contain: &["mutably borrowed by insert; m can't be used"],
    },
    // CR13 (crtri): `(&*q).len()` borrows *q; the raw pointer q is copied,
    // not borrowed.
    ShapeExpect {
        name: "cr_p13_unsafe",
        must_contain: &["*q is immutably borrowed by len through the raw pointer q; q itself isn't borrowed."],
        must_not_contain: &["q's value is immutably borrowed by len"],
    },
    // NC2 (ver13): out is dropped only when the `?` returns early; on success
    // it is moved into the Ok the closure returns (rustc witness w17.rs).
    // clos1: the closure's body is drawn inline, each on out's own column.
    ShapeExpect {
        name: "v13_s43_closure_q_returns_local",
        must_contain: &[
            "On the early-return `?` at L7 path, out goes out of scope here; out's resource is dropped here",
            // txfix19: out is moved into the Ok the closure returns; was "…its value was moved to the caller at L9."
            "out goes out of scope. No resource is dropped: its value became part of the value returned to the caller at L9.",
        ],
        must_not_contain: &["if the closure runs, out is dropped", "its value was moved to the caller at L9"],
    },
    // #2026 / #2025 (ver13): nothing borrows cur itself; `cur = next`
    // coerces next: &Box<List> to a reference to the List inside the Box.
    ShapeExpect {
        name: "v13_s01_cons_build_loop",
        must_contain: &["Copy from a shared reference to the List inside next's Box to cur."],
        must_not_contain: &["A borrow of cur ends here", "a shared reference to **next to cur"],
    },
    // CR11 (crtri): the ƒ text named the shadowed binding; println! reads
    // the newest one.
    ShapeExpect {
        name: "v13_s03_shadow_reuse_call",
        must_contain: &["println! borrows s₃ for formatting through an implicit shared reference, so s₃ isn't moved"],
        must_not_contain: &["println! borrows s for formatting", "so s isn't moved"],
    },
    ShapeExpect {
        name: "v13_s04_shadow_ref_then_value",
        must_contain: &["println! borrows name₃ for formatting through an implicit shared reference, so name₃ isn't moved"],
        must_not_contain: &["println! borrows name for formatting", "so name isn't moved"],
    },
    ShapeExpect {
        name: "v13_s22_shadow_in_loop_call",
        must_contain: &["println! borrows s₂ for formatting through an implicit shared reference"],
        must_not_contain: &["println! borrows s for formatting", "so s isn't moved"],
    },
    ShapeExpect {
        name: "cr_n06_utf8",
        must_contain: &["println! borrows ééééééééé₂ for formatting"],
        must_not_contain: &["println! borrows ééééééééé for formatting"],
    },
    // CR15 (crtri, ver13): `continue 'rows` leaves the inner loop; it doesn't
    // go on with it.
    ShapeExpect {
        name: "v13_s08_labeled_continue_local",
        must_contain: &["If the outer loop `'rows` goes on through the `continue` at L9 (leaving this loop), x goes out of scope here."],
        must_not_contain: &["goes on through the `continue` at L9, x goes out of scope"],
    },
    // CR25 (crtri): the guard's s.len() gets a reference to opt's payload,
    // not to opt. CR18: the guarded arm's label keeps its guard.
    ShapeExpect {
        name: "v13_s09_guard_move",
        must_contain: &["A shared reference to the Some payload of opt is passed to len"],
        must_not_contain: &["opt is passed to len by shared reference", "On the Some(s) path, the Some payload of opt was moved to s at L10"],
    },
    // CR18 (crtri): v takes data.0 only when the guard holds.
    ShapeExpect {
        name: "v13_s41_guard_moves_then_fallback",
        must_contain: &["On the (v, true) if !v.is_empty() path: Move from data.0 to v."],
        must_not_contain: &["On the (v, true) path"],
    },
    // CR18 (crtri): one arm can't be on the If and the Else path at once.
    ShapeExpect { name: "v13b_f08_return_in_loop_in_arm", must_contain: &[], must_not_contain: &["/ If / Else path"] },
    // NC1 (ver13): each or-pattern alternative binds x from its own place;
    // one label for both moves said x receives both.
    ShapeExpect {
        name: "v13b_f07min_m4",
        must_contain: &["On the (Some(x), None) path: Move from", "On the (None, Some(x)) path: Move from"],
        must_not_contain: &["| (None, Some(x)) path: Move from"],
    },
    // vfix5 (short-circuit operands): in `c && consume(s)` (a let and a
    // return value) s moves to consume only if c is true; if c is false s
    // is dropped at its scope end. Moved here from KNOWN_WRONG (intR13).
    ShapeExpect {
        name: "s0_short_circuit_operand",
        must_contain: &["If c is true: s's resource is moved to consume", "If c is true: Move from s to consume"],
        must_not_contain: &["=s's resource is moved to consume", "=Move from s to consume"],
    },
    // NC4 (ver13b, fixed by vfix5): `**r += 1` writes a through the reference
    // stored in slot / in refs' elements; slot and refs are not modified
    // (slot's pointer is unchanged). Moved here from KNOWN_WRONG (intR13).
    // d2's remaining "when r points into it (r points into a's or b's value)"
    // is imprecise (r points into refs' elements; vfix5 follow-up 2), so only
    // the referent's name is pinned.
    ShapeExpect {
        name: "v13b_f03_option_mut_juggle",
        must_contain: &["a's value is modified through r"],
        must_not_contain: &["slot's value is modified through r", "slot's resource is modified through r"],
    },
    ShapeExpect {
        name: "v13b_d2_vec_of_mut_refs",
        must_contain: &["a's value is modified through r", "b's value is modified through r"],
        must_not_contain: &["refs's resource is modified through r", "refs's value is modified through r"],
    },
    // #2027 (ver13b): refused since #565. MIR binds x to `&((*a) as
    // Some).0` on the first alternative and to `&((*b) as Some).0` on the
    // second (probes/o1_describe.mir), so x can refer to either.
    ShapeExpect {
        name: "v13b_f07min_m1",
        must_contain: &[
            "x can refer to the caller's value (initially the Some payload of *a) or the caller's value (initially the Some payload of *b).",
            // (d46r1, maintainer 12-12: clone's result is a new String, not x's: the
            // sentence moved off x's L5 dot to clone's own return ƒ, clone>caller.)
            "clone: On the (Some(x), None) | (None, Some(x)) path: the value returned by x.clone is returned to the caller",
            "a's reference is copied into a tuple (not the resource it points to).",
        ],
        must_not_contain: &[
            "x is a shared reference to the caller's value (initially the Some payload of *a)",
            "x is a shared reference to the caller's value (initially the Some payload of *b)",
        ],
    },
    // CR17 (crtri): the trait default method's body is drawn.
    ShapeExpect {
        name: "cr_n08_omitted",
        must_contain: &["self isn't used in this function; the caller's borrow continues at least until the call returns."],
        must_not_contain: &[],
    },
    // cxrt1 F1: MIR constructs the closure at the literal, then moves the
    // same closure type out of task.run (w07_original / same_closure_type).
    ShapeExpect {
        name: "cxrt1_p07_generic_closure_field",
        must_contain: &["Move from task.run to callback", "output (by mutable reference)"],
        must_not_contain: &["Closure callback captures: task.run", "Closure capture (move) from task.run to callback"],
    },
    // cxrt1 F2: rustc E0425 before the user's let; the other MIR `iter`
    // belongs to ForLoop desugaring, not another source declaration.
    ShapeExpect {
        name: "cxrt1_p22_iter_by_ref",
        must_contain: &["iter, mutable"],
        must_not_contain: &["A different variable from the iter declared", "Shadows the iter"],
    },
    // cxrt1 F4: MIR passes &mut ((*deref_result).0) to String::push.
    // String::push(&mut writable, '!') is rejected with E0308.
    ShapeExpect {
        name: "cxrt1_p28_ref_map",
        must_contain: &["A mutable reference to writable.0 is passed to push (as self)"],
        must_not_contain: &["writable is passed to push by mutable reference"],
    },
    // cxrt1 imprecise-note review: Result cannot contain Ok and Err
    // references simultaneously; rustc's typed downcast is conditional.
    ShapeExpect {
        name: "cxrt1_p19_result_as_deref",
        must_contain: &["When present, the reference stored in the Err payload of viewed", "When present, the reference stored in the Ok payload of viewed"],
        must_not_contain: &["The reference stored in the Err payload of viewed", "The reference stored in the Ok payload of viewed"],
    },
    ShapeExpect {
        name: "cxrt1_f4_guard_reference",
        must_contain: &["writable.0 is passed to push", "(as self, implicitly borrowed)", "mutable reborrow — writable can't be used until push returns"],
        must_not_contain: &["reference to *writable.0", "writable is passed to push by mutable reference"],
    },
    // Preserve the true diverging-initializer clause: this binding never
    // exists on the panic arm, unlike an earlier binding whose value moved.
    ShapeExpect {
        name: "cxrt1_f3_unbound_panic",
        must_contain: &["this arm never reaches the end of the conditional", "each arm that reaches the end of the conditional produces a value"],
        must_not_contain: &["each arm produces a value"],
    },
    // str8 (CR50): "later" means CFG execution order, not source row order.
    // Loop repoints on an earlier row remain reachable via the back-edge, and
    // a reborrow made at the loop's bottom stays live into the next pass's top.
    ShapeExpect {
        name: "str8_loop_repoint_bottom_read_top",
        must_contain: &[
            "r is given another reference",
            "The resource r points to is mutably borrowed by first through r; the reference r holds can't be used while the borrow is live, but r itself can be given a new reference",
            "The resource r points to is mutably borrowed by s through r; the reference r holds can't be used while the borrow is live, but r itself can be given a new reference",
            "A mutable reference through r is passed to first. first may read or write through it (mutable reborrow — the reference r holds can't be used while the borrow is live, but r itself can be given a new reference)",
        ],
        must_not_contain: &[
            "The resource r points to is mutably borrowed by first through r; r can't be used while the borrow is live",
            "The resource r points to is mutably borrowed by s through r; r can't be used while the borrow is live",
            "r can't be used while the reborrow is live",
            "r can't be used until first returns",
        ],
    },
    // str8 (CR50): a sibling match arm on a larger row never executes after an
    // earlier arm, so a call reborrow in the first arm ends when push returns.
    ShapeExpect {
        name: "str8_match_arm_after_continuation",
        must_contain: &[
            "A mutable reference through r is passed to push (as self). push may read or write through it (mutable reborrow — r can't be used until push returns)",
            "A mutable reference to a is made here for touch's argument. touch is called at L36 and may read or write through it",
            "A mutable reference to b is made here for touch's argument. touch is called at L36 and may read or write through it",
            "This borrow ends when touch returns",
        ],
        must_not_contain: &[
            "r can't be used while the reborrow is live",
        ],
    },
    // str8 (CR50): closures defined above their calls capture at definition
    // and release their borrows when the call finishes.
    ShapeExpect {
        name: "str8_closure_defined_above_call",
        must_contain: &[
            "Closure len captures a shared reference to s",
            "len's immutable borrow ends; the borrow checker tracks a borrow of s",
            "Closure append captures a mutable reference to s",
            "This borrow ends when append returns",
        ],
        must_not_contain: &[
            "s can't be used while the reborrow is live",
        ],
    },
];

/// False text the plugin still prints on a shapes program, each with the
/// issue or round that owns the fix (CLAUDE.md: say so next to it). The
/// test fails when an entry's text is gone: move it to `must_not_contain`.
const KNOWN_WRONG: &[(&str, &str, &str)] = &[
    // Empty since intR13: vfix5 fixed S0's four entries (short-circuit
    // operands and NC4), now `must_not_contain` pins in SHAPE_TOOLTIPS.
];

// ─── Rendering ──────────────────────────────────────────────────────

fn plugin_env() {
    static SET: std::sync::Once = std::sync::Once::new();
    SET.call_once(|| {
        let ok = std::process::Command::new("cargo")
            .args(["rv-plugin", "--help"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "`cargo rv-plugin` not on PATH. Run `cargo install --path rustviz-plugin --locked` before `cargo test`.");
        env::set_var("RV_RUNNER", "local");
        common::use_render_cache();
    });
}

type RenderCell = Arc<OnceLock<Result<Arc<Rustviz>, String>>>;

/// Each program is rendered once per test binary.
fn render(name: &str) -> Result<Arc<Rustviz>, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, RenderCell>>> = OnceLock::new();
    let cell = CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(name.to_owned())
        .or_default()
        .clone();
    cell.get_or_init(|| {
        plugin_env();
        Rustviz::new(&source(name)).map(Arc::new).map_err(|e| e.to_string())
    })
    .clone()
}

/// Renders `names` on all cores, so the serial checks hit the cache.
fn prerender(names: &[String]) {
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(names.len()).max(1);
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = names.get(i) else { break };
                let _ = render(name);
            });
        }
    });
}

/// Every tooltip line of a timeline as the student reads it: the same
/// decoding as `corpus.rs`' `tooltip_lines` (attribute unescaped, a
/// lead-in expanded onto its bullets, tags stripped, entities decoded).
fn tooltip_lines(timeline: &str) -> Vec<String> {
    let decode = |s: &str| s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
    let mut out = Vec::new();
    for chunk in timeline.split("data-tooltip-text=\"").skip(1) {
        let Some(end) = chunk.find('"') else { continue };
        let unescaped = common::contract::expand_lead_in(&decode(&chunk[..end]));
        for line in unescaped.split("<br>") {
            let mut clean = String::with_capacity(line.len());
            let mut in_tag = false;
            for ch in line.chars() {
                match ch {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag => clean.push(c),
                    _ => {}
                }
            }
            let clean = decode(&clean);
            out.push(clean.strip_prefix("• ").map(str::to_owned).unwrap_or(clean));
        }
    }
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// MIR temporaries (`_3`) in `text` that `src` doesn't declare as a name.
fn mir_temporaries(text: &str, src: &str) -> Vec<String> {
    let words = |s: &str| -> Vec<String> {
        let chars: Vec<char> = s.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let before_ok = i == 0 || !(is_ident_char(chars[i - 1]) || chars[i - 1] == '.' || chars[i - 1] == '$');
            if chars[i] == '_' && before_ok && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                if j == chars.len() || !is_ident_char(chars[j]) {
                    out.push(chars[i..j].iter().collect());
                }
                i = j;
            } else {
                i += 1;
            }
        }
        out
    };
    let declared = words(src);
    words(text).into_iter().filter(|w| !declared.contains(w)).collect()
}

/// Internal names a tooltip must never show a student.
fn leaks(line: &str, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needle in ["{closure@", ".rs:", "internal error", "Anonymous", "<cap"] {
        if line.contains(needle) {
            out.push(needle.to_owned());
        }
    }
    let chars: Vec<char> = line.chars().collect();
    if chars.windows(2).any(|w| w[0] == '%' && w[1].is_ascii_digit()) {
        out.push("%N".to_owned());
    }
    out.extend(mir_temporaries(line, src).into_iter().map(|t| format!("MIR temporary {t}")));
    out
}

fn check_rendered(name: &str, rv: &Rustviz) -> Vec<String> {
    let mut problems = Vec::new();
    let code = rv.code_panel_string();
    let timeline = rv.timeline_panel_string();
    for (panel, svg) in [("code", &code), ("timeline", &timeline)] {
        if !svg.trim_start().starts_with("<svg") {
            problems.push(format!("{panel} panel is not SVG"));
        } else if let Some(e) = common::svg::xml_error(svg) {
            problems.push(format!("{panel} panel is not well-formed XML: {e}"));
        } else {
            problems.extend(common::svg::rv_problems(svg).into_iter().map(|p| format!("{panel} panel: {p}")));
        }
    }
    if !timeline.contains("tooltip-trigger") {
        problems.push("the timeline has no tooltip-trigger elements".to_owned());
    }
    let empty = timeline
        .split("data-tooltip-text=\"")
        .skip(1)
        .filter(|c| c.split('"').next().is_some_and(|t| t.trim().is_empty()))
        .count();
    if empty > 0 {
        problems.push(format!("{empty} empty tooltip(s)"));
    }
    let src = source(name);
    for line in tooltip_lines(&timeline) {
        let found = leaks(&line, &src);
        if !found.is_empty() {
            problems.push(format!("leaks {found:?}: {line:?}"));
        }
    }
    problems
}

#[test]
fn shapes_render_cleanly() {
    let names = all_shapes();
    assert!(names.len() >= 100, "only {} shapes programs in {:?}", names.len(), shapes_dir());
    prerender(&names);
    let mut failures = Vec::new();
    for name in &names {
        let refusal = KNOWN_REFUSALS.iter().find(|r| r.name == name);
        match (render(name), refusal) {
            (Ok(rv), None) => {
                for p in check_rendered(name, &rv) {
                    failures.push(format!("{name}: {p}"));
                }
            }
            (Err(e), None) => failures.push(format!("{name}: the plugin failed: {e}")),
            (Err(e), Some(r)) => {
                if !e.contains("can't visualize this program yet") || !e.contains(r.message) {
                    failures.push(format!("{name}: refused, but not with #{}'s message {:?}: {e}", r.issue, r.message));
                }
            }
            (Ok(_), Some(r)) => failures.push(format!(
                "{name}: renders now; remove it from KNOWN_REFUSALS (and check #{} is fixed), then pin its text",
                r.issue
            )),
        }
    }
    assert!(failures.is_empty(), "{} problem(s) in {} shapes programs:\n  {}", failures.len(), names.len(), failures.join("\n  "));
}

fn forbidden_present(forbid: &str, lines: &[String]) -> bool {
    if let Some(whole) = forbid.strip_prefix('=') {
        lines.iter().any(|l| l == whole)
    } else if let Some(start) = forbid.strip_prefix('^') {
        lines.iter().any(|l| l.starts_with(start))
    } else {
        lines.iter().any(|l| l.contains(forbid))
    }
}

fn lines_of(name: &str) -> Result<Vec<String>, String> {
    render(name).map(|rv| tooltip_lines(&rv.timeline_panel_string()))
}

#[test]
fn shapes_expected_tooltips() {
    let names: Vec<String> = SHAPE_TOOLTIPS.iter().map(|e| e.name.to_owned()).collect();
    prerender(&names);
    let mut failures = Vec::new();
    for e in SHAPE_TOOLTIPS {
        let lines = match lines_of(e.name) {
            Ok(l) => l,
            Err(err) => {
                failures.push(format!("{}: the plugin failed: {err}", e.name));
                continue;
            }
        };
        let missing: Vec<&str> = e.must_contain.iter().copied().filter(|w| !lines.iter().any(|l| l.contains(w))).collect();
        let present: Vec<&str> = e.must_not_contain.iter().copied().filter(|f| forbidden_present(f, &lines)).collect();
        if !missing.is_empty() || !present.is_empty() {
            failures.push(format!(
                "{}: missing {missing:?}; unexpectedly present {present:?}; tooltips:\n    {}",
                e.name,
                lines.join("\n    ")
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n  "));
}

// cxrt1 F3: each rustc witness borrows the moved name after the operation
// and gets E0382, not E0425. The binding still exists until its closing
// brace. Check the row as well as the sentence: the true final-scope
// explanation must stay, while the duplicate panic-path mark must go.
#[test]
fn shapes_cxrt1_scope_end_rows() {
    let cases = [
        ("cxrt1_p21_scan_state", "prefix", 11, 13),
        ("cxrt1_p21_scan_state", "counts", 11, 13),
        ("cxrt1_p23_vec_splice", "replacement", 11, 13),
        ("cxrt1_p23_vec_splice", "removed", 11, 13),
        ("cxrt1_p23_vec_splice", "old", 11, 13),
        ("cxrt1_p30_weak_try_unwrap", "strong", 9, 13),
        ("cxrt1_p42_option_insert_ref", "fresh", 9, 13),
        ("cxrt1_p43_get_or_insert_capture", "fallback", 9, 13),
        ("cxrt1_p43_get_or_insert_capture", "builder", 9, 13),
        ("cxrt1_f3_assert", "moved", 6, 8),
        ("cxrt1_f3_assert_eq", "moved", 6, 8),
        ("cxrt1_f3_debug_assert", "moved", 6, 8),
        ("cxrt1_f3_panic", "moved", 6, 8),
        ("cxrt1_f3_unwrap", "moved", 6, 8),
        ("cxrt1_f3_expect", "moved", 6, 8),
        ("cxrt1_f3_index", "moved", 6, 8),
    ];
    let mut failures = Vec::new();
    for (name, var, panic_row, end_row) in cases {
        let rv = render(name).unwrap();
        let marks = common::contract::svg_marks(&rv.timeline_panel_string());
        let must_not_contain = format!("{var} goes out of scope");
        if marks.iter().any(|m| m.line == panic_row && m.text.contains(&must_not_contain)) {
            failures.push(format!("{name}:{panic_row}: premature {must_not_contain}"));
        }
        if !marks.iter().any(|m| m.line == end_row && m.text.contains(&must_not_contain)
            && m.text.contains("No resource is dropped")) {
            failures.push(format!("{name}:{end_row}: missing true moved-binding scope end for {var}"));
        }
    }
    // w25_original MIR and w25_temporary_drop's trace both end these
    // insert-result temporaries at their own statements, before the assert.
    let rv = render("cxrt1_p25_btree_split_append").unwrap();
    let marks = common::contract::svg_marks(&rv.timeline_panel_string());
    for (statement, expr) in [(6, "left.insert(1,"), (7, "left.insert(2,")] {
        let must_not_contain = format!("The temporary created by {expr}");
        if marks.iter().any(|m| m.line == 12 && m.text.contains(&must_not_contain) && m.text.contains("ends here")) {
            failures.push(format!("p25: temporary ends again at assertion: {expr}"));
        }
        if !marks.iter().any(|m| m.line == statement && m.text.contains(expr) && m.text.contains("is dropped at the end of this statement")) {
            failures.push(format!("p25: missing actual statement-end for {expr}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn shapes_known_wrong_still_printed() {
    let names: Vec<String> = KNOWN_WRONG.iter().map(|k| k.0.to_owned()).collect();
    prerender(&names);
    let mut stale = Vec::new();
    for (name, text, owner) in KNOWN_WRONG {
        match lines_of(name) {
            Ok(lines) if forbidden_present(text, &lines) => {}
            Ok(_) => stale.push(format!(
                "{name}: {text:?} is no longer printed ({owner}): move it to SHAPE_TOOLTIPS' must_not_contain"
            )),
            Err(e) => stale.push(format!("{name}: the plugin failed: {e}")),
        }
    }
    assert!(stale.is_empty(), "{}", stale.join("\n  "));
}

/// Every program says what shape it is and which review found it, and
/// every list entry names a real program.
#[test]
fn shapes_are_documented_and_lists_name_programs() {
    let names = all_shapes();
    for name in &names {
        let src = source(name);
        let mut lines = src.lines();
        let (l1, l2) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
        assert!(
            l1.starts_with("// shape: ") && l2.starts_with("// Found by "),
            "{name}: the first two lines must be `// shape: <class>: <what>.` and `// Found by <review> (<probe>).`"
        );
    }
    let listed = SHAPE_TOOLTIPS
        .iter()
        .map(|e| e.name)
        .chain(KNOWN_WRONG.iter().map(|k| k.0))
        .chain(KNOWN_REFUSALS.iter().map(|r| r.name));
    for name in listed {
        assert!(names.iter().any(|n| n == name), "{name} is listed but is not a program in {:?}", shapes_dir());
    }
    for e in SHAPE_TOOLTIPS {
        assert!(!e.must_contain.is_empty() || !e.must_not_contain.is_empty(), "{}: an entry with no pins", e.name);
    }
}

#[test]
fn mir_temporary_check_spares_declared_names() {
    assert_eq!(mir_temporaries("_1 is a shared reference to _0", "let _0 = 1; let _1 = &_0;"), Vec::<String>::new());
    assert_eq!(mir_temporaries("Move from _3 to x", "let x = f();"), vec!["_3".to_owned()]);
    assert_eq!(mir_temporaries("field t._1 and x_2", ""), Vec::<String>::new());
    assert_eq!(leaks("rate 5%3", ""), vec!["%N".to_owned()]);
}
