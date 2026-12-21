//! A value delivered in an arm is not yet bound in the source.
use super::{brief_conditions::edit, render, render_source, Document};

fn pending(svg: &str, column: &str, at: usize, count: usize) {
    let doc = Document::parse(svg).unwrap();
    let mut waiting = 0;
    let mut bound = 0;
    for n in doc.descendants().filter(|n| {
        n.attribute("data-rv-var") == Some(column)
            && matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
            && !n.has_attribute("data-rv-part")
            && n.attribute("data-rv-mark")
                .is_some_and(|s| s.contains(";p=own."))
            && !n.attribute("data-rv-state").unwrap().ends_with("gray")
    }) {
        let row = n
            .attribute("data-rv-line")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let end = n
            .attribute("data-rv-line-end")
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let id = n.attribute("data-rv-id").unwrap();
        let dotted = if row < at && end <= at {
            assert_eq!(
                n.attribute("data-rv-state"),
                Some("full_privilege_uninit"),
                "{id}"
            );
            waiting += 1;
            true
        } else if row == at {
            bound += 1;
            false
        } else {
            continue;
        };
        let mut lines = 0;
        for child in doc.descendants().filter(|q| {
            q.has_tag_name("line")
                && (q.ancestors().any(|p| p == n)
                    || q.attribute("data-rv-id")
                        .is_some_and(|s| s.strip_prefix(id).is_some_and(|t| t.starts_with('/'))))
        }) {
            assert!(
                child.attribute("style").unwrap().contains(if dotted {
                    "stroke-dasharray: 4 4;"
                } else {
                    "stroke-dasharray: none;"
                }),
                "{id}"
            );
            lines += 1;
        }
        assert!(lines > 0, "{id}");
    }
    assert_eq!(waiting, count);
    assert_ne!(bound, 0);
}

#[test]
fn staged_match_reference_waits_through_the_returning_bevel() {
    let src = include_str!("../../../rustviz-plugin/tests/book/c6_10_match_guard.rs");
    edit(
        src,
        r#""negative""#,
        r#"{ let _ = msg; "negative" }"#,
        Some("E0425"),
    );
    edit(src, "println!", "let _: &str = msg; println!", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render(dir.path(), "c6_10_match_guard");
    pending(&panel, "msg", 7, 4);
}

#[test]
fn an_unreachable_arm_does_not_publish_the_other_values_early() {
    let src = include_str!("../../../rustviz-plugin/tests/book/m_11_unreachable_arm.rs");
    edit(
        src,
        r#"String::from("even")"#,
        r#"{ let _ = &s; String::from("even") }"#,
        Some("E0425"),
    );
    edit(src, "println!", "let _ = &s; println!", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render(dir.path(), "m_11_unreachable_arm");
    pending(&panel, "s", 7, 2);
}

#[test]
fn one_prepared_reference_crosses_an_early_return_before_binding() {
    let src = r#"fn choose(item: Option<&'static str>)->Option<&'static str> {
    let text = match item {
        Some(a) => a,
        None => return None,
    };
    Some(text)
}
"#;
    edit(
        src,
        "return None",
        "{ let _ = text; return None }",
        Some("E0425"),
    );
    edit(src, "Some(text)", "let _: &str = text; Some(text)", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "early", &src, false);
    pending(&panel, "text", 5, 2);
}

#[test]
fn prepared_aggregate_waits_along_both_sides_of_the_jump() {
    let src = r#"struct Split(String, String);
fn aggregate_initializer(c: bool, a: String) {
    let result = if let binding = a {
        if c { return; }
        Split(binding, String::new())
    } else {
        Split(String::new(), String::new())
    };
    println!("{}", result.1);
}
"#;
    edit(src, "if c", "let _ = &result.0; if c", Some("E0425"));
    edit(
        src,
        "println!",
        "let _: &String = &result.0; println!",
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "staged_jump", src, false);
    for subject in ["result", "result.0", "result.1"] {
        pending(&panel, subject, 8, 4);
    }
}

#[test]
fn single_rail_does_not_grant_access_before_the_match_finishes() {
    let src = r#"fn run(arg: Option<String>, other: String) {
    let mut v = match arg {
        Some(x) => x,
        None => {
            drop(other);
            return;
        }
    };
    v.clear(); drop(v);
}
"#;
    edit(src, "drop(other)", "let _ = &v; drop(other)", Some("E0425"));
    edit(
        src,
        "v.clear()",
        "let _: &mut String = &mut v; v.clear()",
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "single", src, false);
    pending(&panel, "v", 8, 4);
}

#[test]
fn a_closure_column_becomes_live_exactly_with_its_binding() {
    for (key, signature, body, count) in [
        ("single", "mut edit", "p.push_str(\"x\");", 1),
        ("two", "edit", "println!(\"{}\", p);", 2),
    ] {
        let src=format!("fn run(b: bool, mut p:String) {{\n    let {signature} = || {{\n        {body}\n    }};\n    if b {{ edit(); }}\n    drop(edit);\n}}\n");
        edit(&src, body, &format!("let _ = &edit; {body}"), Some("E0425"));
        edit(&src, "if b", "let _ = &edit; if b", None);
        let dir = tempfile::tempdir().unwrap();
        let (panel, _) = render_source(dir.path(), key, &src, false);
        let doc = Document::parse(&panel).unwrap();
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some("edit@L2-5:line:full_privilege"))
            .unwrap();
        assert_eq!(
            n.attribute("data-tooltip-text"),
            Some("The new edit isn’t in scope until its let ends.")
        );
        assert_eq!(
            n.attribute("data-tooltip-brief"),
            Some("edit comes into scope after the let on L4.")
        );
        let mut sides = 0;
        for side in n.descendants().filter(|n| n.has_tag_name("line")) {
            let style = side
                .attribute("style")
                .unwrap()
                .split_once("stroke-dasharray: ")
                .unwrap()
                .1
                .split(';')
                .next()
                .unwrap();
            let lengths = style
                .split_ascii_whitespace()
                .map(|n| n.parse::<usize>().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(lengths.len() % 2, 0);
            let ink = lengths
                .iter()
                .enumerate()
                .flat_map(|(i, len)| std::iter::repeat_n(i % 2 == 0, *len))
                .collect::<Vec<_>>();
            let y = |key| side.attribute(key).unwrap().parse::<f64>().unwrap() as usize;
            assert_eq!(ink.len(), y("y2") - y("y1"));
            // No intervening arrows in the body. L2 to L4 spans two rows.
            assert!(ink.len() > 60);
            assert!(ink
                .iter()
                .enumerate()
                .all(|(i, paint)| *paint == (i >= 60 || i % 8 < 4)));
            sides += 1;
        }
        assert_eq!(sides, count);
    }
}

fn restriction(svg: &str, id: &str, words: &str) {
    let doc = Document::parse(svg).unwrap();
    let n = super::review_paths::at(&doc, id);
    assert!(
        n.attribute("class")
            .unwrap()
            .split_whitespace()
            .any(|c| c == "tooltip-trigger"),
        "{id}"
    );
    for a in ["data-tooltip-text", "data-tooltip-brief"] {
        assert_eq!(n.attribute(a), Some(words), "{id} {a}");
    }
    assert!(!n.attribute("data-rv-proofs").unwrap().is_empty());
    assert_eq!(n.attribute("data-rv-state"), Some("full_privilege_uninit"));
}

#[test]
fn waiting_restriction_on_both_even_and_odd_arms() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render(dir.path(), "m_11_unreachable_arm");
    for row in ["4-5", "5-6"] {
        for part in ["", "/side1", "/side2"] {
            restriction(
                &panel,
                &format!("s@L{row}:branch_line:full_privilege_uninit{part}"),
                "s isn’t in scope until its let ends.",
            );
        }
    }
}

#[test]
fn waiting_restriction_on_a_continuing_arm() {
    let src = include_str!("../../../rustviz-plugin/tests/exit_continue_in_match.rs");
    edit(
        src,
        "Err(_) => continue,",
        "Err(_) => { let _ = &n; continue },",
        Some("E0425"),
    );
    edit(src, "if n > 0", "let _ = &n; if n > 0", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "unbound_continue", src, true);
    restriction(
        &panel,
        "n@L20-21:line:full_privilege_uninit",
        "n isn’t in scope until its let ends.",
    );
}

#[test]
fn waiting_restriction_applies_to_the_whole_aggregate() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(
        dir.path(),
        "unbound_aggregate",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_review_1873.rs"),
        true,
    );
    for name in ["result", "result.0", "result.1"] {
        for (row, suffix) in [
            ("136-137", ""),
            ("137-139", ""),
            ("137-139", "#2"),
            ("137-139", "#3"),
        ] {
            restriction(
                &panel,
                &format!("{name}@L{row}:line:full_privilege_uninit{suffix}"),
                "result isn’t in scope until its let ends.",
            );
        }
    }
}

fn bound_bracket(src: &str, name: &str, bound: usize, last: usize, caption: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, _) = render_source(dir.path(), "bound_bracket", src, true);
    let doc = Document::parse(&panel).unwrap();
    let mut found = vec![];
    for n in doc.descendants().filter(|n| {
        n.attribute("data-rv-var") == Some(name) && n.attribute("data-rv-kind") == Some("bracket")
    }) {
        let range = (
            n.attribute("data-rv-line")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            n.attribute("data-rv-line-end")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
        );
        found.push(range);
        assert_eq!(n.attribute("data-tooltip-text"), Some(caption));
        assert!(n
            .attribute("data-tooltip-brief")
            .is_some_and(|s| !s.is_empty()));
    }
    assert_eq!(found, [(bound, last)]);
}
#[test]
fn waiting_bracket_on_a_diverging_nested_match() {
    bound_bracket(
        r#"fn tag_band(major: u8, minor: u8, s: String) -> String {
    let prefix = match major {
        1..=3 => match minor {
            0..=9 => "v1",
            _ => return String::from("bad-minor"),
        },
        _ => return String::from("bad-major"),
    };
    format!("{prefix}:{s}")
}
"#,
        "prefix",
        8,
        9,
        "prefix is an immutable reference.",
    );
}
#[test]
fn waiting_bracket_on_a_guarded_loop_result() {
    bound_bracket(
        r#"fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => return out,
            Some(s) if s.len() > 4 => s,
            Some(_) => return out,
            None => return out,
        };
        out.push(s);
    }
    out
}
"#,
        "s@b3_p0",
        9,
        10,
        "s(L4) is an immutable reference.",
    );
}

#[test]
fn waiting_for_a_closure_moved_at_its_first_call() {
    let src = include_str!("../../../rustviz-plugin/tests/fnonce_call_copy_result.rs");
    edit(src, "let w = v;", "let _ = &g; let w = v;", Some("E0425"));
    edit(src, "let k = g();", "let _ = &g; let k = g();", None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "moved_capture", src, false);
    let doc = Document::parse(&svg).unwrap();
    let line = super::review_paths::at(&doc, "g@L6-10:line:full_privilege");
    assert_eq!(
        line.attribute("data-tooltip-text"),
        Some("The new g isn’t in scope until its let ends.")
    );
    assert_eq!(
        line.attribute("data-tooltip-brief"),
        Some("g comes into scope after the let on L9.")
    );
    let mut sides = 0;
    for n in line.descendants().filter(|n| n.has_tag_name("line")) {
        let style = n.attribute("style").unwrap();
        assert!(
            style.contains("stroke-dasharray: 4 4 ") && style.ends_with(" 30 0;"),
            "{style}"
        );
        sides += 1;
    }
    assert!(sides > 0);
}
