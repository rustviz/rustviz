//! A value made by the middle arm bypasses the returning else. Both
//! rails and the turn into the join must agree about where it is live.
use super::*;

fn pauses(d: &Document<'_>, last_else: usize, join: usize) {
    let before = port_id(
        d,
        &format!(
            "engine@L{}-{last_else}:branch_line:full_privilege",
            last_else - 1
        ),
    );
    let after = port_id(
        d,
        &format!("engine@L{join}-{}:line:full_privilege", join + 1),
    );
    assert_eq!(
        before.attribute("data-hash"),
        after.descendants().find_map(|n| n.attribute("data-hash"))
    );
    let exit = join - 1;
    let mut strokes = 0;
    let mut rails = 0;
    for n in d.descendants().filter(|n| {
        n.attribute("data-rv-var") == Some("engine")
            && n.attribute("data-rv-kind") == Some("branch_line")
            && n.attribute("data-rv-line")
                .is_some_and(|s| s.parse::<usize>().unwrap() >= last_else)
    }) {
        let a = n
            .attribute("data-rv-line")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let b = n
            .attribute("data-rv-line-end")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert!((a, b) == (last_else, exit) || (a, b) == (exit, join));
        assert_eq!(
            n.attribute("data-rv-state"),
            Some("full_privilege_gray"),
            "a value acquired by the middle arm is not available inside the final else"
        );
        for key in ["data-tooltip-text", "data-tooltip-brief"] {
            assert_eq!(n.attribute(key), Some("This path skips the else branch."));
        }
        if n.has_tag_name("polygon") {
            strokes += 1;
        }
        if matches!(n.attribute("data-rv-part"), Some("side1" | "side2")) {
            assert!(n
                .attribute("style")
                .is_some_and(|s| s.contains("stroke-dasharray: 4 4")));
            rails += 1;
        }
    }
    assert_eq!((strokes, rails), (3, 6));
}

#[test]
fn late_else_if_value_bypasses_return() {
    inspect_turn(
        "late_else_if_value_bypasses_return",
        r#"fn main() {
    let kind = "boat";
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else if kind == "bike" {
        engine = String::from("legs");
    } else {
        println!("unknown");
        return;
    }
    println!("{engine}");
}
"#,
        |d| pauses(d, 8, 11),
    );
}

#[test]
fn late_else_if_value_bypasses_a_read_on_the_exit() {
    inspect_turn(
        "late_else_if_value_bypasses_a_read_on_the_exit",
        r#"fn setup(kind: &str) {
    let engine: String;
    if kind == "car" {
        engine = String::from("diesel");
    } else if kind == "bike" {
        engine = String::from("legs");
    } else {
        println!("unknown {kind}");
        return;
    }
    println!("{kind} runs on {engine}");
}
fn main() {
    setup("car");
    setup("boat");
}
"#,
        |d| pauses(d, 7, 10),
    );
}

#[test]
fn else_if_initializer_waits_for_the_let_to_finish() {
    inspect_turn(
        "else_if_initializer_waits_for_the_let_to_finish",
        r#"fn pick(a: Option<String>, b: Option<String>) -> String {
    let out = if let Some(x) = a {
        x
    } else if let Some(y) = b {
        y
    } else {
        return String::from("none");
    };
    out
}
fn main() { pick(None, None); }
"#,
        |d| {
            for (interval, suffix) in [("6-7", ""), ("7-8", ""), ("7-8", "#2")] {
                let k = format!("out@L{interval}:branch_line:full_privilege_uninit{suffix}");
                let segment = port_id(d, &k);
                assert_eq!(
                    segment.attribute("data-tooltip-text"),
                    Some("out isn’t in scope until its let ends.")
                );
            }
        },
    );
}

#[test]
fn late_else_if_value_bypasses_a_continue() {
    inspect_turn(
        "late_else_if_value_bypasses_a_continue",
        r#"fn main() {
    let kinds = ["car", "bike", "boat"];
    for kind in kinds {
        let engine: String;
        if kind == "car" {
            engine = String::from("diesel");
        } else if kind == "bike" {
            engine = String::from("legs");
        } else {
            println!("unknown");
            continue;
        }
        println!("{engine}");
    }
}
"#,
        |d| pauses(d, 9, 12),
    );
}
