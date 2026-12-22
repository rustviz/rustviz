//! Reaching MoveOut and Init at a branch entrance and after its join.
//! The variants writes_before and writes_read probe the two cuts.
use super::{
    replay,
    review_paths::{at, inspect},
};

#[test]
fn both_fields_absent_before_the_first_restore() {
    // bb0 takes _1.0 and _1.1, then branches. Neither is back yet.
    inspect("writes", WRITES, |doc| {
        for suffix in ["", "#2"] {
            let row = at(doc, &format!("a@L4-5:branch_line:full_privilege{suffix}"));
            for attr in [replay::TEXT, replay::BRIEF] {
                let words = row.attribute(attr).unwrap();
                assert!(
                    words.contains("a.0 and a.1")
                        && words.contains("moved out")
                        && !words.contains("may")
                        && words.contains("a.2"),
                    "{words}"
                );
            }
        }
    });
}
#[test]
fn all_normal_returns_restored_the_field_used_next() {
    // The normal stores in bb2 and bb9 both initialize _1.0. Only
    // bb5 initializes _1.1. The move of _1.0 in bb12 follows this gap.
    inspect("writes", WRITES, |doc| {
        let row = at(doc, "a@L9-10:line:full_privilege");
        let words = row.attribute(replay::TEXT).unwrap();
        assert!(
            words.contains("a.1 may have been moved out")
                && words.contains("You can still read a.0 and a.2."),
            "{words}"
        );
        let short = row.attribute(replay::BRIEF).unwrap();
        assert!(
            short.contains("Possible move of a.1.") && short.contains("a.0 and a.2 still usable."),
            "{short}"
        );
    });
}
#[test]
fn a_common_move_and_one_of_two_siblings() {
    // bb2 constructs { _5, move _1.1, move _1.2 }, bb5 constructs
    // { move _1.0, _6, move _1.2 }. Both reach bb7 after initialization.
    for value in ["t", "t.x", "t.y", "t.z"] {
        super::brief_conditions::edit(
            BRANCHUPDATE, "let b = u.z;", &format!("let _ = &{value}; let b = u.z;"), Some("E0382"),
        );
    }
    inspect("branchupdate", BRANCHUPDATE, |doc| {
        let row = at(doc, "t@L7-9:line:full_privilege_uninit");
        let sides = row.descendants().filter(|n| n.has_tag_name("line")).collect::<Vec<_>>();
        assert!(!sides.is_empty());
        assert!(sides.iter().all(|n| n.attribute("style").unwrap().contains("stroke-dasharray: 4 4;")));
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = row.attribute(attr).unwrap();
            assert!(
                words.starts_with("t.z ")
                    && words.contains("Either t.x or t.y")
                    && words.matches("moved out").count() == 2
                    && !words.contains("may"),
                "{words}"
            );
        }
    });
}

const WRITES: &str = r#"fn f(mut a: (String,String,String), c: bool) {
    let x = a.0;
    let y = a.1;
    if c {
        a.0 = y;
        a.1 = x;
    } else {
        a.0 = x;
    }
    drop(a.0);
}
"#;

const BRANCHUPDATE: &str = r#"struct T { x: String, y: String, z: String }
fn f(mut t: T, c: bool) {
    let u = if c {
        T { x: String::new(), ..t }
    } else {
        T { y: String::new(), ..t }
    };
    let b = u.z;
}
"#;

// The guard commits either A.0 or B.1 on bb14/bb11. The fallback
// moves both fields of its own variant, in bb6/bb5, before bb20.
#[test]
fn an_alternative_moves_fields_of_the_selected_variant() {
    inspect("orpat", ORPAT, |doc| {
        for attr in [replay::TEXT, replay::BRIEF] {
            let first = at(doc, "v@L4-5:branch_line:full_privilege_uninit")
                .attribute(attr)
                .unwrap();
            assert!(
                first.starts_with(
                    "Either the first field of A(…) or the second field of B(…) in v "
                ),
                "{first}"
            );
            for suffix in ["", "#2"] {
                let all = at(
                    doc,
                    &format!("v@L5-6:branch_line:full_privilege_uninit{suffix}"),
                )
                .attribute(attr)
                .unwrap();
                assert!(
                    all.starts_with("Both fields of A(…) or both fields of B(…) ")
                        && all.contains("moved out."),
                    "{all}"
                );
            }
            let either = at(doc, "v@L6-7:line:full_privilege_uninit")
                .attribute(attr)
                .unwrap();
            assert!(either.starts_with("A(…)’s first field or B(…)’s second field moved out, possibly both fields of that variant."),"{either}");
        }
    });
}

const ORPAT: &str = r#"enum E { A(String,String), B(String,String) }
fn f(v: E) {
    match v {
        E::A(x, _) | E::B(_, x) if x.is_empty() => drop(x),
        E::A(a,b) | E::B(b,a) => drop((a,b)),
    }
}
"#;
