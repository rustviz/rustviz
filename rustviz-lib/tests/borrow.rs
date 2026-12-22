//! Structural assertions on borrow visualization for canonical borrow
//! shapes. Pins the gains from the borrow-visualization PR so future
//! changes don't silently regress them.
//!
//! Each test compiles a snippet through the local plugin backend and
//! inspects the resulting timeline panel SVG for properties that
//! describe correctness without pinning exact pixel coordinates:
//!
//!   * The expected hover strings are present.
//!   * A reference parameter has no loan-end arrow back to itself.
//!   * The borrow-region path (`<path ... staticref ...>` or its
//!     mutref counterpart) has a non-zero vertical extent.
//!   * The lender's timeline has at least one Solid segment AND at
//!     least one Hollow segment (state transitions visible).
//!
//! These tests use the same `RV_RUNNER=local` backend as `corpus.rs`
//! and require `cargo install --path rustviz-plugin --locked` first.

mod common;

use common::svg::attr;
use std::env;

use rustviz_lib::Rustviz;

fn run(src: &str) -> Rustviz {
    env::set_var("RV_RUNNER", "local");
    common::use_render_cache();
    Rustviz::new(src).unwrap_or_else(|e| panic!("plugin error:\n{}", e))
}

/// Strip the styled `&lt;span …&gt;…&lt;/span&gt;` wrappers that
/// `fmt_style` puts around variable names in tooltip text. Tests
/// don't care about the inline-styling noise; they want to assert on
/// the prose. After this pass `Immutable borrow from x to r` matches
/// even though the raw SVG has spans wrapping `x` and `r`.
fn strip_tooltip_styling(timeline: &str) -> String {
    let mut out = timeline.to_string();
    out = out.replace("&lt;/span&gt;", "");
    // Drop everything from `&lt;span` up to the closing `&gt;`. The
    // intermediate text (the inline `style="…"`) varies, but the
    // closing `&gt;` is the first one *after* the opening tag.
    while let Some(start) = out.find("&lt;span") {
        if let Some(rel) = out[start..].find("&gt;") {
            out.replace_range(start..start + rel + 4, "");
        } else {
            break;
        }
    }
    out
}

fn timeline_of(src: &str) -> String {
    strip_tooltip_styling(&run(src).timeline_panel_string())
}

/// Find each `d="…"` on a `staticref`/`mutref` borrow-region path and
/// return its raw value. Useful for verifying the trapezoid spans a
/// real range rather than collapsing to a point.
fn ref_line_paths(timeline: &str) -> Vec<String> {
    let mut out = Vec::new();
    // Crude SVG scrape — fine for tests, where the format is stable.
    for tag in timeline.split("<path ") {
        if !(tag.contains("staticref") || tag.contains("mutref")) {
            continue;
        }
        if let Some(start) = tag.find("d=\"") {
            let rest = &tag[start + 3..];
            if let Some(end) = rest.find('"') {
                out.push(rest[..end].to_string());
            }
        }
    }
    out
}

/// `d="M x1 y1 l dx dy v V l -dx dy"` — extract the `v V` magnitude.
/// Returns 0 if the path doesn't match the expected shape.
fn ref_line_v(d: &str) -> f64 {
    let v_marker = match d.find(" v ") {
        Some(i) => i + 3,
        None => return 0.0,
    };
    let rest = &d[v_marker..];
    let end = rest.find(' ').unwrap_or(rest.len());
    rest[..end].parse::<f64>().unwrap_or(0.0)
}

/// True if at least one timeline `<line class="solid" data-hash="HASH">`
/// segment exists.
fn has_solid_segment_for(timeline: &str, hash: u64) -> bool {
    let needle = format!("data-hash=\"{}\"", hash);
    timeline
        .split("<line ")
        .any(|seg| seg.contains(&needle) && seg.contains("class=\"solid"))
}

/// True if at least one hollow `<path ... data-hash=HASH ... class="hollow…">`
/// segment exists.
fn has_hollow_segment_for(timeline: &str, hash: u64) -> bool {
    let needle = format!("data-hash=\"{}\"", hash);
    timeline
        .split("<path ")
        .any(|seg| seg.contains(&needle) && seg.contains("class=\"hollow"))
}

/// Look up the timeline hash assigned to a label (e.g. "r" or "r.w") so
/// tests don't have to hard-code declaration order. Returns `None` if no
/// matching `<text … class="label" … data-hash=N>label</text>` is found.
fn label_hash(timeline: &str, label: &str) -> Option<u64> {
    for tag in timeline.split("<text ") {
        if !tag.contains("class=\"label") {
            continue;
        }
        // The label text follows the opening tag's `>`.
        let after_open = match tag.find('>') {
            Some(i) => &tag[i + 1..],
            None => continue,
        };
        let text_end = after_open.find('<').unwrap_or(after_open.len());
        if after_open[..text_end].trim() == label {
            let hash_marker = match tag.find("data-hash=\"") {
                Some(i) => i + "data-hash=\"".len(),
                None => continue,
            };
            let rest = &tag[hash_marker..];
            let end = rest.find('"').unwrap_or(rest.len());
            if let Ok(h) = rest[..end].parse::<u64>() {
                return Some(h);
            }
        }
    }
    None
}

#[test]
fn fn_param_ref_loan_spans_body_and_no_phantom_die() {
    // Canonical screenshot example: f(&x) with fn f(s: &String) { *s }.
    // Pre-fix: emitted "Return immutably borrowed resource from s to *s"
    // at the signature line, with a v=0 ref-line trapezoid.
    let src = "\
fn main() {
    let x = String::from(\"hello\");
    f(&x);
    println!(\"{}\", x);
}

fn f(s: &String) {
    println!(\"{}\", *s);
}
";
    let timeline = timeline_of(src);

    assert!(
        !common::svg::rv_elements(&timeline).iter().any(|e| e.kind == "arrow"
            && e.event.as_deref() == Some("static_die") && e.var.as_deref() == Some("s")
            && matches!(e.to.as_deref(), Some("s" | "*s"))),
        "phantom loan-end arrow from the reference parameter to itself"
    );
    assert!(
        timeline.contains("s receives an immutable reference from the caller."),
        "fn-param-ref init tooltip missing"
    );
    assert!(
        timeline.contains("s is an immutable reference."),
        "ref-line tooltip missing"
    );
    // The caller's loan of x is over when f returns.
    assert!(timeline.contains("The immutable borrow of x ends when f returns."));

    // The loan region for s should span the fn body (lines 7–9), so
    // the staticref path's v should be substantially > 0.
    let lines = ref_line_paths(&timeline);
    assert!(!lines.is_empty(), "no staticref/mutref path emitted for s");
    let v = ref_line_v(&lines[0]);
    assert!(
        v > 10.0,
        "fn-param-ref loan region collapsed (v={}); path={:?}",
        v,
        lines[0]
    );

    // x is `let x` (immutable), so its timeline renders Hollow
    // throughout — the loan is visualized on s's side via the
    // dashed trapezoid, not by varying the lender's stroke style.
    let x_hash = label_hash(&timeline, "x").expect("x header missing");
    assert!(
        has_hollow_segment_for(&timeline, x_hash),
        "x's hollow timeline segment missing"
    );
}

#[test]
fn within_scope_immutable_borrow_renders_full_loan() {
    // `let r = &x; use r; use x` — borrow spans declaration to last
    // use of r, then x recovers FullPrivilege.
    let src = "\
fn main() {
    let x = String::from(\"hello\");
    let r = &x;
    println!(\"{}\", r);
    println!(\"{}\", x);
}
";
    let timeline = timeline_of(src);

    assert!(timeline.contains("r is an immutable reference to x. You can read x through r."));
    assert!(timeline.contains("r receives an immutable reference to x."));
    // r is last used by the first println!, so x is free again before the
    // second one.
    assert!(timeline.contains("x is borrowed immutably through r. You can read x, but can’t move it, assign to it or borrow it mutably."));
    assert!(timeline.contains("The immutable borrow of x created for r ends when the call in println! returns."));

    let lines = ref_line_paths(&timeline);
    assert!(!lines.is_empty(), "no staticref path emitted for r");
    assert!(
        ref_line_v(&lines[0]) > 10.0,
        "within-scope loan region collapsed: {:?}",
        lines[0]
    );

    let x_hash = label_hash(&timeline, "x").expect("x header missing");
    assert!(has_hollow_segment_for(&timeline, x_hash));
}

#[test]
fn multiple_immutable_borrows_share_the_lender() {
    // `let y = &x; let z = &x;` — both refs alive simultaneously
    // through their last use; x is Hollow across the union.
    let src = "\
fn main() {
    let x = String::from(\"hello\");
    let y = &x;
    let z = &x;
    println!(\"{} {}\", y, z);
}
";
    let timeline = timeline_of(src);

    assert!(timeline.contains("y receives an immutable reference to x."));
    assert!(timeline.contains("z receives an immutable reference to x."));
    assert!(timeline.contains("x is borrowed immutably through y and z."), "both loans are live from L4 to L5");
    for holder in ["y", "z"] {
        assert!(timeline.contains(&format!("The immutable borrow of x created for {holder} ends when the call in println! returns.")));
    }

    let lines = ref_line_paths(&timeline);
    assert!(
        lines.len() >= 2,
        "expected two ref-line trapezoids (one each for y and z), got {}",
        lines.len()
    );
    for d in &lines {
        assert!(
            ref_line_v(d) > 10.0,
            "loan trapezoid collapsed: {:?}",
            d
        );
    }
}

#[test]
fn immutable_struct_renders_hollow_and_drops_at_oos() {
    // `let r = Rect { .. }` — r is an immutable Struct binding.
    // Both r and its fields r.w / r.h should render Hollow (not
    // Solid; they can't be reassigned). Rect is non-Copy (no derive)
    // but holds only integers, so it has no drop glue: nothing is
    // dropped at OOS and the tooltip says only "goes out of scope"
    // (#484: "resource" is for values that need drop). The same goes
    // for the Copy fields r.w / r.h.
    let src = "\
struct Rect { w: u32, h: u32 }

fn main() {
    let r = Rect { w: 30, h: 50 };
    println!(\"{} {}\", r.w, r.h);
}
";
    let timeline = timeline_of(src);

    // Non-Copy struct with nothing to drop: plain OOS tooltip.
    assert!(
        timeline.contains("r goes out of scope"),
        "expected plain OOS tooltip for r, not found"
    );
    assert!(
        !timeline.contains("r goes out of scope. Its resource is dropped."),
        "r has nothing to drop: should NOT carry the drop suffix"
    );

    // Copy fields: plain OOS tooltip, NO "Its resource is dropped".
    for who in ["r.w", "r.h"] {
        let plain = format!("{} goes out of scope", who);
        assert!(
            timeline.contains(&plain),
            "expected plain OOS tooltip for {}, not found",
            who
        );
        let bad = format!("{} goes out of scope. Its resource is dropped.", who);
        assert!(
            !timeline.contains(&bad),
            "{} is Copy (u32) — should NOT carry the drop suffix",
            who
        );
    }

    // r is immutable → no Solid segment on r's timeline; Hollow
    // throughout. Hash assignment for the struct case is
    // implementation-detail-y (struct itself + each field each take
    // a hash), so look r up by its label rather than hard-coding.
    let r_hash = label_hash(&timeline, "r")
        .expect("could not locate hash for label 'r' in timeline");
    assert!(
        has_hollow_segment_for(&timeline, r_hash),
        "r's hollow segment missing — immutable struct should be Hollow"
    );
    assert!(
        !has_solid_segment_for(&timeline, r_hash),
        "r is immutable; should not render any Solid segment"
    );
}

#[test]
fn copy_owner_oos_omits_drop_indicator_and_suffix() {
    // Primitives implement Copy → no Drop glue runs at OOS, so the
    // tooltip should NOT carry "Its resource is dropped" and no
    // drop-triangle dot should be emitted. A non-Copy owner in the
    // same snippet still gets the drop suffix; lets us verify that
    // the gate is per-RAP, not workspace-wide.
    let src = "\
fn main() {
    let n: i32 = 5;
    let s = String::from(\"hi\");
    println!(\"{} {}\", n, s);
}
";
    let timeline = timeline_of(src);

    // i32 owner — bare OOS, no drop suffix.
    assert!(
        timeline.contains("n goes out of scope"),
        "expected plain OOS tooltip for n"
    );
    assert!(
        !timeline.contains("n goes out of scope. Its resource is dropped."),
        "n is i32 (Copy) — should NOT carry the drop suffix"
    );

    // String owner — drop suffix present.
    assert!(
        timeline.contains("s goes out of scope. Its resource is dropped."),
        "expected drop tooltip for s (non-Copy String)"
    );

    // No drop-dot group should be emitted for n. The drop-dot
    // template wraps `<circle>` + `<polygon>` in a single
    // `<g data-hash="{hash}" ... data-tooltip-text="{...}">` —
    // looking for an n-hashed group whose tooltip mentions the
    // drop suffix detects the drop wrapper specifically (regular
    // OOS dots don't carry that suffix).
    let n_hash = label_hash(&timeline, "n")
        .expect("could not locate hash for label 'n' in timeline");
    let drop_group = format!("data-hash=\"{}\"", n_hash);
    for line in timeline.lines() {
        if line.contains("<g ")
            && line.contains(&drop_group)
            && line.contains("Its resource is dropped")
        {
            panic!("found a drop wrapper bound to n (Copy type): {}", line);
        }
    }
}

#[test]
fn struct_with_ref_field_models_borrow_chain() {
    // Tutorial "Struct with lifetime" example, condensed: a value
    // sliced out of `n` flows through a method chain into `first`,
    // which is then stored in a struct field `i.p`. After the
    // borrow-chain + ref-field plumbing, both `first` and `i.p`
    // should appear as immutable borrows of `n`, each with a
    // visible loan-region trapezoid, and `i.p` should land inside
    // i's struct bounding box.
    let src = "\
struct Excerpt<'a> {
    p: &'a str,
}

fn some_function() {
    let n = String::from(\"Ok. I'm fine.\");
    let first = n.split('.').next().expect(\"...\");
    let i = Excerpt { p: first };
}

fn main() {
    some_function();
}
";
    let timeline = timeline_of(src);

    // split borrows n. The Split iterator, next's Option and expect's &str
    // all carry that loan into first, so n can't be changed or moved while
    // first is in use.
    assert!(timeline.contains("split borrows n immutably."), "no borrow of n for split");
    assert!(
        timeline.contains("lasts, you can’t move n, change it or borrow it mutably."),
        "first doesn't keep n borrowed; got tooltips:\n{timeline}"
    );
    assert!(timeline.contains("first is an immutable reference."), "first's ref-line tooltip missing");

    // i.p is a reborrow through first. Its borrow starts and ends on the
    // literal's dot, which has no bracket (#1611). i is never used again
    // and Excerpt has no Drop impl, so the loan of n ends there too, not at
    // the end of the scope (#1310).
    assert!(timeline.contains("i.p now holds an immutable reborrow through first."), "i.p isn't modelled as a reference");
    assert!(timeline.contains("The immutable borrow of n ends here."), "i.p didn't return its borrow to n");

    // first's ref-line spans a row (from `split` to the literal); i.p's
    // would span none (only the literal's dot, #1310), so it isn't drawn
    // (#1611).
    let lines = ref_line_paths(&timeline);
    assert!(
        lines.len() == 1,
        "expected a ref-line for first only, got {:?}",
        lines
    );
    assert!(
        lines.iter().any(|d| ref_line_v(d) > 10.0),
        "first's loan trapezoid collapsed: {:?}",
        lines
    );

    // Struct bounding box around i + i.p is drawn.
    let raw = run(src).timeline_panel_string();
    assert!(
        raw.contains("<rect id=\""),
        "struct bounding box missing for Excerpt"
    );
}

#[test]
fn struct_box_renders_when_struct_group_is_last_in_iteration() {
    // The bounding `<rect>` around r/r.field timelines is finalised
    // when compute_column_layout transitions from a struct member
    // to a non-struct RAP. If the struct happens to occupy the
    // highest hashes (e.g. when fn parameters of ref types take
    // smaller hashes — `&self` and `rect: &Rectangle` here), no
    // non-struct RAP follows and the box used to never be pushed.
    let src = "\
struct Rectangle {
    width: u32,
    height: u32,
}

impl Rectangle {
    fn area(&self) -> u32 { self.width * self.height }
}

fn print_area(rect: &Rectangle) {
    println!(\"{}\", rect.area());
}

fn main() {
    let r = Rectangle { width: 30, height: 50 };
    print_area(&r);
    println!(\"{}\", r.width);
}
";
    let timeline = run(src).timeline_panel_string();

    // (A field has a column where the function uses the field: r.width.)
    // Box template emits `<rect id="HASH" …/>`. We don't pin
    // dimensions; existence is the property under test.
    assert!(
        timeline.contains("<rect id=\""),
        "expected struct bounding box <rect> in timeline panel, found none"
    );
}

#[test]
fn mutable_borrow_takes_lender_to_revoked() {
    // `let y = &mut x` — lender x transitions to RevokedPrivilege
    // during the loan; y is the active mutable reference.
    let src = "\
fn main() {
    let mut x = String::from(\"hello\");
    let y = &mut x;
    y.push_str(\" world\");
    println!(\"{}\", x);
}
";
    let timeline = timeline_of(src);

    assert!(timeline.contains("y receives a mutable reference to x (requires mut on x)."));
    assert!(timeline.contains("x is mutably borrowed through y. You can’t use x directly here."));
    assert!(timeline.contains("y is a mutable reference to x. You can read and change x through y."));
    // y is last used by push_str, so println! can read x.
    assert!(timeline.contains("The mutable borrow of x created for y ends when push_str returns."));

    let lines = ref_line_paths(&timeline);
    assert!(!lines.is_empty());
    assert!(
        ref_line_v(&lines[0]) > 10.0,
        "mutable loan region collapsed: {:?}",
        lines[0]
    );
}

#[test]
fn struct_field_definitions_render_with_their_types() {
    // Regression: annotate_struct_field used to overwrite the
    // entire `name: Type` declaration with just the field name,
    // erasing the type annotation. This pins that the rendered
    // code panel keeps `x: i32` and `y: String` intact.
    let src = "\
struct Foo {
    x: i32,
    y: String,
}

fn main() {
    let _y = String::from(\"bar\");
    let f = Foo { x: 5, y: _y };
    println!(\"{}\", f.x);
    println!(\"{}\", f.y);
}
";
    let code_panel = run(src).code_panel_string();
    let stripped: String = code_panel
        .lines()
        .map(|l| {
            // strip inline tags so we can match the bare prose
            let mut out = l.to_string();
            while let (Some(o), Some(c)) = (out.find('<'), out.find('>')) {
                if o < c { out.replace_range(o..=c, ""); } else { break; }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        stripped.contains("x: i32,"),
        "field type `i32` missing from rendered struct definition"
    );
    assert!(
        stripped.contains("y: String,"),
        "field type `String` missing from rendered struct definition"
    );
}

#[test]
fn struct_box_aligns_with_per_fn_label_row() {
    // The struct bounding `<rect>` used to hardcode y=50, which
    // matched the legacy "all labels at top of SVG" layout. After
    // per-fn label positioning, the box has to follow its parent
    // struct's fn — otherwise it floats away from the columns it's
    // supposed to enclose. Pin: the box's y_top equals the f-group
    // label_y minus 20 (the box vertically centers on the label
    // row, which is 30px tall).
    let src = "\
struct Foo {
    x: i32,
    y: String,
}

fn main() {
    let f = Foo { x: 5, y: String::from(\"bar\") };
    println!(\"{} {}\", f.x, f.y);
}
";
    let timeline = run(src).timeline_panel_string();

    // Locate the f-group variable label y. Labels render as
    // `<text x="..." y="Y" data-hash="H" class="label …" …>f<tspan>|</tspan>*f</text>`
    // for refs and `…>name</text>` for owners. We want the parent
    // struct label `f`, which is an owner-style Struct RAP.
    let label_y: i64 = timeline
        .lines()
        .find_map(|l| {
            if !l.contains("class=\"label") { return None; }
            // strip nested tags from the body so `f<tspan>|</tspan>*f`
            // collapses to `f|*f`; bare label `f` stays `f`.
            let open = l.find("<text")?;
            let body_start = l[open..].find('>')? + open + 1;
            let body_end = l[body_start..].find("</text>")? + body_start;
            let mut bare = String::new();
            let mut depth = 0;
            for ch in l[body_start..body_end].chars() {
                match ch { '<' => depth += 1, '>' => depth -= 1, _ if depth == 0 => bare.push(ch), _ => {} }
            }
            if bare.trim() == "f" || bare.starts_with("f|") {
                attr(&l[open..body_start], "y")?.parse().ok()
            } else {
                None
            }
        })
        .expect("could not locate label `f` in timeline");

    // Locate the struct box `<rect …/>`.
    let rect_line = timeline
        .lines()
        .find(|l| l.trim_start().starts_with("<rect"))
        .expect("expected struct bounding box <rect> in timeline");
    let box_y: i64 = attr(rect_line, "y").and_then(|s| s.parse().ok()).unwrap();
    let box_h: i64 = attr(rect_line, "height").and_then(|s| s.parse().ok()).unwrap();

    // Box vertically centers on label row: top = label_y - 20.
    assert_eq!(
        box_y,
        label_y - 20,
        "struct box y={} does not align with f-group label_y={} (expected box_y = label_y - 20)",
        box_y, label_y
    );
    assert_eq!(box_h, 30, "struct box height changed unexpectedly");
}
