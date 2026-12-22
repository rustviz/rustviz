//! Each guard tests a reference before its arm can copy n.
use super::*;

// A reachable loan can still have its corner hidden under the
// successful copy. Check both painted edges against every shaft leg.
fn clear_bend(d: &Document<'_>, test: Pos) {
    let arrow = port_id(d, "score>n@L3:arrow:copy");
    let coords = arrow
        .descendants()
        .find(|n| n.has_tag_name("polyline"))
        .unwrap()
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    assert!(coords.len() >= 4 && coords.len() % 2 == 0);
    let away = |p: Pos, r: f64| {
        for leg in coords.windows(4).step_by(2) {
            let (x, y) = (leg[0], leg[1]);
            let (u, v) = (leg[2] - x, leg[3] - y);
            let t = (((p.0 - x) * u + (p.1 - y) * v) / (u * u + v * v).max(1e-9)).clamp(0., 1.);
            assert!(
                dist(p, (x + t * u, y + t * v)) >= r,
                "first copy crowds {p:?}"
            );
        }
    };
    away(test, 10.);
    for side in ["bevel1", "bevel2"] {
        let name = format!("score@L2-4:branch_line:full_privilege_gray/{side}");
        let piece = port_id(d, &name);
        away((coord(piece, "x1"), coord(piece, "y1")), 5.);
        away((coord(piece, "x2"), coord(piece, "y2")), 5.);
    }
}

fn consecutive(d: &Document<'_>) {
    let first = "score@L3:dot:static_lend+static_reacquire+duplicate";
    let commit = "score@L4:dot:static_reacquire+duplicate";
    let refuse = "score@L4:dot:conditional_release";
    let matching = d
        .descendants()
        .filter_map(|n| n.attribute("data-rv-id"))
        .filter(|k| k.starts_with("score@L4:dot:borrow#occ"))
        .collect::<Vec<_>>();
    let [borrow] = matching.as_slice() else {
        panic!("one loan for the second test")
    };
    fork(d, first, borrow, "score>n@L3:arrow:copy");
    let test = decision_point(d, borrow);
    let success = decision_point(d, commit);
    let failed = decision_point(d, refuse);
    let start = decision_point(d, first);
    let tail = shaft(d, "score>n@L4:arrow:copy");
    assert!(
        dist(tail, success) < 7. && dist(tail, test) > 10.,
        "the copy must leave the success point"
    );
    assert!((test.0 - success.0).abs() < 1. && success.1 >= test.1 + 12.);
    assert!(reaches(d, first, start, test));
    assert!(reaches(d, first, test, failed));
    assert!(!reaches(d, first, success, failed));
    decision_bridge(d, test, failed);
    clear_bend(d, test);
    let fork = decision_point(d, "score@L2:dot:branch");
    let hash = port_id(d, first).attribute("data-hash").unwrap();
    let mut none = false;
    for segment in d
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash))
    {
        let a = (coord(segment, "x1"), coord(segment, "y1"));
        let b = (coord(segment, "x2"), coord(segment, "y2"));
        if dist(a, fork) < 3.0 {
            assert!(
                (b.0 - start.0).abs() < 3.0 || b.0 > failed.0 + 12.,
                "Some must enter the first test"
            );
            none |= b.0 > failed.0 + 12.;
        }
    }
    assert!(none, "None must skip both tests");
    // Both sides of the fallback corner already carry a caption.
    // A straightened elbow must not silently remove those surfaces.
    for part in ["bevel1", "bevel2"] {
        let key = format!("score@L2-7:branch_line:full_privilege_gray/{part}");
        let join = port_id(d, &key);
        for attr in ["data-tooltip-brief", "data-tooltip-text"] {
            assert!(join.attribute(attr).is_some_and(|v| !v.is_empty()));
        }
        let tip = (coord(join, "x1"), coord(join, "y1"));
        assert!(dist(tip, failed) > 12. && dist(tip, test) > 12.);
    }
}

#[test]
fn guarded_grade() {
    inspect_turn(
        "guarded_grade",
        r#"fn describe(score: Option<u32>) -> String {
    match score {
        Some(n) if n >= 90 => String::from("great"),
        Some(n) if n >= 50 => {
            let left = 90 - n;
            format!("{left} below great")
        }
        Some(_) => String::from("try again"),
        None => String::from("absent"),
    }
}
fn main() {
    let mut scores = vec![Some(95), Some(60), None];
    scores.push(Some(10));
    for s in scores {
        println!("{}", describe(s));
    }
}
"#,
        consecutive,
    );
}

#[test]
fn two_pattern_copies() {
    inspect_turn(
        "two_pattern_copies",
        r#"pub fn discount(score: Option<u16>) -> u16 {
    match score {
        Some(n) if n > 80 => n / 2,
        Some(n) if n > 40 => {
            let rate = n / 4;
            rate
        }
        Some(_) => 0,
        None => 1,
    }
}
"#,
        consecutive,
    );
}

#[test]
fn guarded_copy_on_external_condition() {
    inspect_turn(
        "guarded_copy_on_external_condition",
        r#"pub fn amount(score: Option<u32>, ok: bool) -> u32 {
    match score {
        Some(n) if n > 90 => n / 2,
        Some(n) if ok => {
            let rate = n / 4;
            rate
        }
        Some(_) => 0,
        None => 1,
    }
}
"#,
        consecutive,
    );
}
