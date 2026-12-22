//! A supplemental dot needs its own active vertical. A shared receiver
//! and its reborrow need the same occurrence and the same condition.
use super::*;
use roxmltree::Node;

fn point(n: Node<'_, '_>, attr: &str) -> f64 {
    n.attribute(attr).unwrap().parse().unwrap()
}

// Check the visible strip, independent of the certificate on the dot.
fn on_arm(
    src: &str,
    name: &str,
    row: usize,
    event: &str,
    arm: usize,
    prep: bool,
    before_release: bool,
) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), event, src, false);
    let doc = Document::parse(&svg).unwrap();
    let line = row.to_string();
    let mut dots = doc.descendants().filter(|n| {
        n.has_tag_name("circle")
            && n.attribute("data-rv-var")
                .is_some_and(|s| s == name || s.split('@').next() == Some(name))
            && n.attribute("data-rv-line") == Some(&line)
            && n.attribute("data-rv-event") == Some(event)
    });
    let dot = dots
        .next()
        .unwrap_or_else(|| panic!("{name} has no {event} dot on row {row}"));
    assert!(dots.next().is_none());
    let hash = dot.attribute("data-hash").unwrap();
    let (x, y) = (point(dot, "cx"), point(dot, "cy"));
    // (A supplemental dot names its arm itself, a placed one in its mark.)
    let leg = dot.attribute("data-rv-leg").or_else(|| {
        dot.attribute("data-rv-mark")?.split(';').find_map(|s| s.strip_prefix("g="))
    });
    let covered=doc.descendants().any(|s|{
        if s.attribute("data-hash")!=Some(hash){return false}
        let group=if s.has_tag_name("polygon") && s.attribute("data-rv-kind").is_none(){s.parent_element().unwrap()}else{s};
        if leg!=group.attribute("data-rv-leg"){return false}
        if !group.attribute("data-rv-leg").and_then(|v|v.rsplit_once('.')).is_some_and(|(_,i)|i.parse()==Ok(arm))
        || group.attribute("data-rv-state").is_some_and(|t|t.ends_with("_gray"))
        || (group.attribute("data-rv-prep")==Some("true"))!=prep{return false}
        if s.has_tag_name("line"){
            return point(s,"x1")==x && point(s,"x2")==x && point(s,"y1")<=y && y<=point(s,"y2")
        }
        if !s.has_tag_name("polygon"){return false}
        let ps=s.attribute("points").unwrap().split_whitespace().map(|p| {
            let (u,v)=p.split_once(',').unwrap();
            (u.parse::<f64>().unwrap(),v.parse::<f64>().unwrap())
        }).collect::<Vec<_>>();
        matches!(ps.as_slice(),[a,b,c,d] if a.0==b.0 && c.0==d.0 && a.0+d.0==2.*x && a.1<=y && y<=b.1)
    });
    assert!(covered, "{name} {event} at ({x},{y}) misses arm {arm}");
    let mut release = false;
    // (A dot split in two carries its attributes on the group.)
    let mark = |n: Node<'_, '_>, attr: &str| {
        n.attribute(attr)
            .or_else(|| n.parent_element()?.attribute(attr))
            .map(str::to_owned)
    };
    for n in doc.descendants().filter(|n| {
        n.has_tag_name("circle") && *n != dot && mark(*n, "data-hash").as_deref() == Some(hash)
    }) {
        let (dx, dy) = (point(n, "cx") - x, point(n, "cy") - y);
        assert!(dx.hypot(dy) >= 10., "{event} hides a distinct event");
        if dx == 0.
            && (10.0..=15.).contains(&dy)
            && mark(n, "data-rv-line").as_ref() == Some(&line)
            && mark(n, "data-rv-event").is_some_and(|s| s.contains("static_reacquire"))
        {
            release = true
        }
    }
    if before_release {
        assert!(release, "missing subsequent release on the same arm")
    }
}

#[test]
fn nested_chain_reborrow_shares_its_own_issue_and_precedes_its_end() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "nested",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1686_e_nested_let_chains_body.rs"),
        false,
    );
    let records = side["records"].as_array().unwrap();
    let relay = records
        .iter()
        .find(|p| {
            p["fact"]["kind"] == "Relay"
                && p["fact"]["receiver"] == "last"
                && p["mark"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("v@L4:dot:"))
        })
        .unwrap();
    let on_dot: Vec<_> = records
        .iter()
        .filter(|p| p["mark"] == relay["mark"])
        .collect();
    let i = on_dot.iter().position(|r| r["id"] == relay["id"]).unwrap();
    assert!(i > 0 && i + 1 < on_dot.len(), "isolated relay");
    let (issue, end) = (on_dot[i - 1], on_dot[i + 1]);
    assert_eq!(issue["fact"]["kind"], "Borrow");
    assert_eq!(end["fact"]["kind"], "End");
    assert_eq!(issue["fact"]["loan"], end["fact"]["loan"]);
    assert_eq!(issue["cue"], relay["cue"]);
    assert!(!relay["cue"].is_null());
    assert_eq!(issue["arm"], relay["arm"]);
    assert_eq!(issue["fact"]["to"]["Call"]["at"], relay["route"][0]);
    assert!(records.iter().any(|r| r["fact"]["kind"] == "End"
        && r["mark"] != relay["mark"]
        && r["fact"]["loan"] == issue["fact"]["loan"]));
    let doc = Document::parse(&svg).unwrap();
    let dot = doc
        .descendants()
        .find(|n| relay["mark"].as_str() == n.attribute("data-rv-id"))
        .unwrap();
    for attr in ["data-tooltip-text", "data-tooltip-brief"] {
        let text = dot.attribute(attr).unwrap();
        assert!(text.contains("last") && text.contains("reborrow"), "{text}");
    }
}

#[test]
fn temporary_end_follows_success() {
    on_arm(
        r#"use std::cell::RefCell;

fn check_both(a: &RefCell<Option<String>>, b: &RefCell<Option<String>>) -> usize {
    if let Some(x) = a.borrow().as_ref() && let Some(y) = b.borrow().as_ref() {
        x.len() + y.len()
    } else {
        *a.borrow_mut() = Some(String::from("reset"));
        0
    }
}

"#,
        "(temporary)",
        5,
        "loan_end",
        0,
        false,
        false,
    );
}

#[test]
fn guard_restriction_precedes_same_row_release() {
    on_arm(
        r#"fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) if s.len() > 4 => s,
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

"#,
        "item",
        6,
        "borrow",
        1,
        false,
        true,
    );
}

#[test]
fn delivery_and_consumption_share_the_taken_arm() {
    on_arm(
        r#"pub fn f(mut v: Vec<String>, mut s: String) -> String {
    loop {
        let old = s;
        let Some(x) = v.pop() else {
            return old;
        };
        if x == old {
            s = x;
            break;
        }
        s = old;
    }
    s
}
"#,
        "x",
        8,
        "consumed",
        0,
        false,
        false,
    );
}

#[test]
fn write_through_field_tracks_its_arm() {
    on_arm(
        include_str!("../../../rustviz-plugin/tests/ref_write_through_local_mut_ref_1361.rs"),
        "hold",
        58,
        "write_through_ref",
        0,
        false,
        false,
    );
}

#[test]
fn return_before_initialization_stops_the_wait() {
    on_arm(
        r#"fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            0 => 'pick: {
                if s.is_empty() { break 'pick s; }
                s.clone()
            },
            1 => return,
            _ => s,
        }
    } else {
        String::new()
    };
    drop(result);
}
"#,
        "result",
        8,
        "scope_end",
        1,
        true,
        false,
    );
}

#[test]
fn boxed_closure_delivery_tracks_the_else_initializer() {
    on_arm(
        r#"fn f(x: String, flag: bool) {
    let choose = if flag {
        let x = x;
        let owned = move |mut x: String| { x.push('a'); x };
        Box::new(owned) as Box<dyn Fn(String) -> String>
    } else {
        let mut x = x;
        x.push('b');
        Box::new(move |x: String| x)
    };
    drop(choose(String::new()));
}
"#,
        "choose",
        9,
        "delivery",
        1,
        true,
        false,
    );
}

#[test]
fn solid_preparation_has_a_place_for_the_result() {
    // The arm has one dot, on the row of the call that returns the value.
    on_arm(
        include_str!(
            "../../../rustviz-plugin/tests/geometry_1907/rv3_1907_2711_23_arrow_along_leg.rs"
        ),
        "s4",
        12,
        "staged_init",
        1,
        true,
        false,
    );
}

// Inspect the final SVG, not the selection metadata. A transfer on another
// column can run across the same row as the late-arriving supplemental dot.
fn clear_transfer(
    source: &str,
    row: usize,
    event: &str,
    from: &str,
    crossing: &str,
    direction: f64,
    above: f64,
) {
    let dir = tempfile::tempdir().unwrap();
    let (xml, _) = render_source(dir.path(), event, source, false);
    let doc = Document::parse(&xml).unwrap();
    let line = row.to_string();
    let on_row = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some(&line);
    let mut dots = doc.descendants().filter(on_row).filter(|n| {
        n.has_tag_name("circle")
            && n.attribute("data-rv-event") == Some(event)
            && n.attribute("data-rv-leg").is_some()
    });
    let dot = dots.next().expect("missing occurrence on arm");
    assert!(dots.next().is_none());
    let x = point(dot, "cx");
    let y = point(dot, "cy");
    let mut arrows = doc.descendants().filter(on_row).filter(|n| {
        n.attribute("data-rv-kind") == Some("arrow")
            && n.attribute("data-rv-event") == Some(crossing)
            && n.attribute("data-rv-var").and_then(|s| s.split('@').next()) == Some(from)
    });
    let arrow = arrows.next().expect("missing crossing transfer");
    assert!(arrows.next().is_none());
    let shaft = arrow
        .children()
        .find(|n| n.attribute("class") == Some("arrow-shaft"))
        .unwrap();
    let Some(path) = shaft.attribute("d") else {
        // A shaft without an arc must keep clear of the dot by itself.
        let ends: Vec<f64> = shaft
            .attribute("points")
            .unwrap()
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        let points: Vec<_> = ends.chunks(2).map(|p| (p[0], p[1])).collect();
        for piece in points.windows(2) {
            let ((a, b), (c, d)) = (piece[0], piece[1]);
            let length = (c - a).powi(2) + (d - b).powi(2);
            let t = (((x - a) * (c - a) + (y - b) * (d - b)) / length).clamp(0., 1.);
            let off = (x - a - t * (c - a)).hypot(y - b - t * (d - b));
            assert!(off >= 10., "straight shaft passes the dot at {off}");
        }
        return;
    };
    let tokens: Vec<_> = path.split_ascii_whitespace().collect();
    // D56's radius 10 arc, with its diameter centred on this dot's x.
    let hop = tokens
        .windows(11)
        .find(|p| {
            p[0] == "L"
                && p[3] == "A"
                && p[4..8] == ["10", "10", "0", "0"]
                && p[1].parse::<f64>() == Ok(x - direction * 10.0)
                && p[9].parse::<f64>() == Ok(x + direction * 10.0)
        })
        .expect("no clearance at this column");
    assert_eq!(hop[8], if direction > 0.0 { "1" } else { "0" });
    assert_eq!(hop[2].parse::<f64>(), Ok(y - above));
    assert_eq!(hop[10], hop[2]);
}

#[test]
fn guard_shaft_clears_the_other_scrutinees_borrow() {
    clear_transfer(
        include_str!(
            "../../../rustviz-plugin/tests/or_pattern_if_let_guard_ref_different_places.rs"
        ),
        5,
        "borrow",
        "t.0",
        "static_borrow",
        1.0,
        3.0,
    );
}

#[test]
fn return_to_struct_clears_the_field_write() {
    clear_transfer(
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1672_struct_mut_borrowed_written_in_arms.rs"
        ),
        10,
        "write_through_ref",
        "r1",
        "mutable_die",
        -1.0,
        0.0,
    );
}

#[test]
fn return_to_holder_clears_the_reference_field_write() {
    clear_transfer(
        include_str!("../../../rustviz-plugin/tests/ref_write_through_local_mut_ref_1361.rs"),
        58,
        "write_through_ref",
        "rh",
        "mutable_die",
        -1.0,
        0.0,
    );
}

#[test]
fn guard_start_clears_the_call_symbol_at_release() {
    let dir = tempfile::tempdir().unwrap();
    let source = r#"fn guarded(x: Option<&String>) -> usize {
    match x {
        Some(s) if !s.is_empty() => s.len(),
        _ => 0,
    }
}
"#;
    let (xml, _) = render_source(dir.path(), "symbol_clearance", source, false);
    let doc = Document::parse(&xml).unwrap();
    let dot = doc
        .descendants()
        .find(|n| {
            n.has_tag_name("circle")
                && n.attribute("data-rv-var") == Some("x")
                && n.attribute("data-rv-line") == Some("3")
                && n.attribute("data-rv-event") == Some("borrow")
        })
        .unwrap();
    let call = doc
        .descendants()
        .find(|n| {
            n.has_tag_name("use")
                && n.attribute("data-rv-kind") == Some("call")
                && n.attribute("data-rv-line") == Some("3")
                && n.attribute("data-hash") == dot.attribute("data-hash")
        })
        .unwrap();
    assert_eq!(point(dot, "cx"), point(call, "x"));
    assert_eq!(point(call, "y") - point(dot, "cy"), 14.0);
}
