//! Reused headers and same-looking columns. Check the visible words at
//! the actual mark, independently of the renderer’s proof log.
use super::{Document, render_source, replay};
use std::{fs, process::Command};

const REASSIGN2: &str = "fn f(x: String, k: bool) {
    let x = if k {
        let x = x;
        x
    } else {
        let mut x = x.clone();
        x
    };
    drop(x);
}
";

const SHADOW: &str = "fn f(x: String, c: bool) {
    let x = if c {
        let x = &x;
        x.len()
    } else {
        drop(x);
        0
    };
    let n = x + 1;
}
";

const MUTSHADOW: &str = "fn f(mut x: String) {
    let x = &mut x;
    x.clear();
    let x = &mut *x;
    x.push('b');
}
";

fn compile(source: &str, error: Option<&str>) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("probe.rs"), source).unwrap();
    let out = Command::new("rustc")
        .current_dir(dir.path())
        .args([
            "--crate-type=lib",
            "--edition=2024",
            "--emit=metadata",
            "-Awarnings",
            "-Dunreachable-code",
            "probe.rs",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.success(), error.is_none(), "{source}\n{stderr}");
    if let Some(code) = error {
        assert!(
            stderr.contains(&format!("error[{code}]")),
            "{source}\n{stderr}"
        );
    }
}

fn draw(fixture: &str, source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    render_source(dir.path(), fixture, source, false).0
}

// A line can have two x₂ dots. Locate each one by the visible column
// and event, then follow its hash to the header, not the other way round.
fn mark<'a>(doc: &'a Document<'_>, id: &str) -> roxmltree::Node<'a, 'a> {
    let mut matches = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(id));
    let n = matches.next().unwrap_or_else(|| panic!("missing {id}"));
    assert!(matches.next().is_none(), "duplicate {id}");
    n
}

fn header<'a>(doc: &'a Document<'_>, dot: &str) -> roxmltree::Node<'a, 'a> {
    let hash = mark(doc, dot).attribute("data-hash").unwrap();
    let mut matches = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("header") && n.attribute("data-hash") == Some(hash)
    });
    let n = matches.next().unwrap();
    assert!(matches.next().is_none());
    n
}

fn both(node: roxmltree::Node<'_, '_>, expect: &[&str], reject: &[&str]) {
    for key in [replay::TEXT, replay::BRIEF] {
        let words = node.attribute(key).unwrap();
        for s in expect {
            assert!(words.contains(s), "{key} missing {s:?} in {words:?}");
        }
        for s in reject {
            assert!(!words.contains(s), "{key} unexpected {s:?} in {words:?}");
        }
    }
}

#[test]
fn shared_header_keeps_each_declaration_and_its_mutability() {
    let svg = draw("reassign2", REASSIGN2);
    let d = Document::parse(&svg).unwrap();
    let branch = header(&d, "x₂@b3_p1@L4:dot:move");
    assert_eq!(branch, header(&d, "x₂@b3_p1@L7:dot:move"));
    let result = header(&d, "x₂@b3_p0@L9:dot:move");
    assert_ne!(branch, result);
    // Both numbers occur, so they must be checked together with
    // the corresponding binding mode, in both directions.
    both(
        branch,
        &[
            "x₂(L3) shadows x. It’s a new immutable variable named x.",
            "x₂(L6) shadows x. It’s a new mutable variable named x.",
        ],
        &[
            "x₂(L2)",
            "x₂(L6) shadows x. It’s a new immutable",
            "x₂(L3) shadows x. It’s a new mutable",
        ],
    );
    both(
        result,
        &["x₂(L2) shadows x. It’s a new immutable variable named x."],
        &["(L3)", "(L6)"],
    );
}

#[test]
fn moving_each_arm_into_the_result_never_names_one_binding_twice() {
    // rustc MIR _3 = move _5 and _3 = move _6. The two StorageDead
    // instructions end _5 and _6 respectively, not _3.
    let svg = draw("reassign2", REASSIGN2);
    let d = Document::parse(&svg).unwrap();
    for (line, decl, exit, path) in [(4, 3, 5, "When k is true"), (7, 6, 8, "In the else branch")] {
        let src = format!("x₂(L{decl})");
        let arrow = format!("x₂@b3_p1>x₂@b3_p0@L{line}:arrow:move");
        both(
            mark(&d, &arrow),
            &[path, &format!("move from {src} to x₂(L2)")],
            &["move from x₂ to x₂", "move from x₂(L2)"],
        );
        let dot = mark(&d, &format!("x₂@b3_p1@L{line}:dot:move"));
        both(
            dot,
            &[
                path,
                &src,
                "moved to x₂(L2)",
                &format!("moved from {src}"),
                "for x₂(L2)",
            ],
            &["moved to x₂.", "from x₂ for x₂"],
        );
        let explain = dot.attribute(replay::TEXT).unwrap();
        assert!(explain.contains(&format!("You can’t use {src}")));
        assert!(explain.contains("before the let finishes."));
        assert_eq!(
            explain.contains("until you assign it a new value"),
            decl == 6
        );
        assert_eq!(
            dot.attribute(replay::BRIEF)
                .unwrap()
                .contains("until reassigned"),
            decl == 6
        );
        both(
            mark(&d, &format!("x₂@b3_p0@L{line}:dot:staged_init")),
            &[
                path,
                "x₂(L2)",
                &format!("moved from {src}"),
                "once the let ends on L8",
            ],
            &[],
        );
        both(
            mark(&d, &format!("x₂@b3_p1@L{exit}:dot:owner_go_out_of_scope")),
            &[path, &src, "scope"],
            &["x₂(L2)", "x₂ goes out of scope", "x₂ leaves scope"],
        );
    }
    both(
        mark(&d, "x₂@b3_p0@L10:dot:owner_go_out_of_scope"),
        &["x₂(L2)", "scope"],
        &["(L6)"],
    );
}

#[test]
fn only_the_else_binding_can_be_reassigned() {
    let edit = "        x = String::new();\n";
    // The review's else_assign is reassign.rs, with the replacement
    // before the else tail. Moving the same line into the true arm fails.
    let src = REASSIGN2.replace("        x\n    };", &format!("{edit}        x\n    }};"));
    compile(&src, None);
    compile(
        &REASSIGN2.replace(
            "        x\n    } else",
            &format!("{edit}        x\n    }} else"),
        ),
        Some("E0384"),
    );
    let svg = draw("reassign", &src);
    let d = Document::parse(&svg).unwrap();
    let dot = "x₂@b3_p1@L8:dot:move";
    both(
        header(&d, dot),
        &["x₂(L6)", "new mutable variable named x"],
        &["x₂(L6) shadows x. It’s a new immutable"],
    );
    both(mark(&d, dot), &["x₂(L6)", "to x₂(L2)"], &["x₂(L3)"]);
    let replacement = d
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|s| s.starts_with("x₂@b3_p1@L7:dot:"))
        })
        .unwrap();
    both(
        replacement,
        &["old value in x₂(L6)", "String::new"],
        &["x₂(L2)", "x₂(L3)"],
    );
}

#[test]
fn same_visible_label_keeps_the_reference_and_len_result_apart() {
    let with_type = |ty| {
        SHADOW.replace(
            "        x.len()",
            &format!("    let _: {ty} = x;\n        x.len()"),
        )
    };
    compile(&with_type("&String"), None);
    compile(&with_type("usize"), Some("E0308"));
    compile(&SHADOW.replace("let n = x + 1;", "let _: usize = x;"), None);
    let svg = draw("shadow", SHADOW);
    let d = Document::parse(&svg).unwrap();
    // bb1: _6 = &(*_5), _3 = String::len(move _6); bb2 ends _5.
    let inner = "x₂@b3_p1@L5:dot:ref_go_out_of_scope";
    let result = "x₂@b3_p0@L4:dot:staged_init";
    assert_eq!(header(&d, inner).text(), header(&d, result).text());
    both(header(&d, inner), &["x₂(L3)"], &["(L2)"]);
    both(header(&d, result), &["x₂(L2)"], &["(L3)"]);
    both(
        mark(&d, inner),
        &["When c is true", "x₂(L3)", "scope"],
        &["(L2)", "x₂ goes out", "x₂ leaves"],
    );
    both(
        mark(&d, result),
        &["x₂(L2)", "usize", "let ends on L8"],
        &["(L3)"],
    );
    both(
        mark(&d, "x₂@b3_p1@L4:call:pass_by_static_reference"),
        &["len", "x₂(L3)"],
        &["(L2)"],
    );
    both(
        mark(&d, "x₂@b3_p1>x@L4:arrow:static_die"),
        &["borrow of x created for x₂(L3) ends", "len"],
        &["(L2)"],
    );
    both(
        mark(&d, "len>x₂@b3_p0@L4:arrow:copy"),
        &["len", "x₂(L2)"],
        &["(L3)"],
    );
    both(
        mark(&d, "x₂@b3_p1@L3-4:bracket:partial_privilege"),
        &["x₂(L3)", "read x through"],
        &["(L2)"],
    );
}

#[test]
fn immutable_binding_of_mutable_reference_allows_writes_through_it() {
    compile(
        &MUTSHADOW.replace("    x.clear();", "    x.push_str(\"ok\");\n    x.clear();"),
        None,
    );
    // A new temporary would also produce E0716. Keep the replacement
    // alive, isolate E0384 for each declaration and check that making
    // just that binding mutable permits the assignment.
    for (decl, call) in [
        ("let x = &mut x;", "x.clear();"),
        ("let x = &mut *x;", "x.push('b');"),
    ] {
        let edited = MUTSHADOW.replace(
            call,
            &format!("let mut spare = String::new();\n    x = &mut spare;\n    {call}"),
        );
        compile(&edited, Some("E0384"));
        compile(
            &edited.replace(decl, &decl.replace("let x", "let mut x")),
            None,
        );
    }
    let svg = draw("mutshadow", MUTSHADOW);
    let d = Document::parse(&svg).unwrap();
    for (label, prior, line) in [("x₂", "x", 2), ("x₃", "x₂", 4)] {
        both(
            mark(&d, &format!("hdr:{label}")),
            &[
                &format!("{label} shadows {prior}"),
                &format!("L{line}"),
                "mutable reference",
                &format!("through {label}"),
                &format!("can’t reassign {label}"),
            ],
            &["new immutable variable", "immutable reference"],
        );
    }
}

#[test]
fn swapping_mut_does_not_swap_the_declarations() {
    let flipped = REASSIGN2
        .replace("let x = x;", "let mut x = x;")
        .replace("let mut x = x.clone();", "let x = x.clone();");
    let assign = |tail| flipped.replace(tail, &format!("        x = String::new();\n{tail}"));
    compile(&assign("        x\n    } else"), None);
    compile(&assign("        x\n    };"), Some("E0384"));
    let svg = draw("opposite_modes", &flipped);
    let d = Document::parse(&svg).unwrap();
    both(
        header(&d, "x₂@b3_p1@L7:dot:move"),
        &[
            "x₂(L3) shadows x. It’s a new mutable variable",
            "x₂(L6) shadows x. It’s a new immutable variable",
        ],
        &[
            "x₂(L3) shadows x. It’s a new immutable variable",
            "x₂(L6) shadows x. It’s a new mutable variable",
        ],
    );
    for (line, mutable) in [(4, true), (7, false)] {
        let n = mark(&d, &format!("x₂@b3_p1@L{line}:dot:move"));
        assert_eq!(
            n.attribute(replay::TEXT)
                .unwrap()
                .contains("until you assign it a new value"),
            mutable
        );
    }
}

const SAME_LINE: &str = "fn f(x: String, c: bool) {
    let x = if c { /* β */ let x = &x;
        x.len()
    } else {
        drop(x);
        0
    };
    let n = x + 1;
}
";

#[test]
fn the_label_distinguishes_two_declarations_even_on_one_line() {
    // The beta before the second let occupies two bytes and one character.
    // rustc: debug x => _3 at 2:9 and debug x => _5 at 2:32.
    let source = SAME_LINE;
    compile(source, None);
    let svg = draw("same_line", source);
    let d = Document::parse(&svg).unwrap();
    let arm = "x₂@b3_p1@L4:dot:ref_go_out_of_scope";
    let dest = "len>x₂@b3_p0@L3:arrow:copy";
    both(
        header(&d, arm),
        &["x₂(L2:C32)"],
        &["L2:C9", "L2:C33", "x₂(L2)"],
    );
    both(mark(&d, arm), &["x₂(L2:C32)", "scope"], &["L2:C9"]);
    both(mark(&d, dest), &["x₂(L2:C9)", "len"], &["L2:C32"]);
}

#[test]
fn a_reused_bracket_identifies_its_own_lender() {
    let source = "fn f(x: String, a: String, b: String, k: bool) {
    if k {
        let x = &a;
        x.len();
    } else {
        let x = &b;
        x.len();
    }
    drop(x);
}
";
    compile(source, None);
    let svg = draw("sibling_references", source);
    let d = Document::parse(&svg).unwrap();
    let upper = mark(&d, "x₂@L3-4:bracket:partial_privilege");
    let lower = mark(&d, "x₂@L6-7:bracket:partial_privilege");
    assert_eq!(upper.attribute("data-hash"), lower.attribute("data-hash"));
    both(
        upper,
        &[
            "x₂(L3) is an immutable reference to a.",
            "read a through x₂(L3)",
        ],
        &["(L6)", "to b"],
    );
    both(
        lower,
        &[
            "x₂(L6) is an immutable reference to b.",
            "read b through x₂(L6)",
        ],
        &["(L3)", "to a"],
    );
    both(
        mark(&d, "x₂>b@L7:arrow:static_die"),
        &["borrow of b created for x₂(L6) ends", "len"],
        &["(L3)"],
    );
}

#[test]
fn a_mutable_binding_holding_a_mutable_reference_can_be_reassigned() {
    let source = "fn f(mut x: String, mut other: String) {
    let mut x = &mut x;
    x.clear();
    x = &mut other;
    x.push('b');
}
";
    compile(source, None);
    compile(&source.replace("let mut x", "let x"), Some("E0384"));
    let svg = draw("mutable_binding", source);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:x₂"),
        &[
            "x₂ shadows x on L2",
            "mutable reference",
            "through x₂",
            "can reassign x₂",
        ],
        &["can’t reassign", "immutable variable"],
    );
}

#[test]
fn one_initializer_can_have_three_plain_labeled_variables() {
    // The same problem arises without a parameter named x. The result
    // and its suppliers are different bindings at the same lexical depth.
    let src = "fn f(k: bool) {
    let x = if k {
        let x = String::new();
        x
    } else {
        let mut x = String::new();
        x.push('e');
        x
    };
    drop(x);
}
";
    compile(src, None);
    let svg = draw("plain_initializer", src);
    let d = Document::parse(&svg).unwrap();
    let first = header(&d, "x@b3_p1@L4:dot:move");
    assert_eq!(first, header(&d, "x@b3_p1@L8:dot:move"));
    both(
        first,
        &["x(L3) is immutable.", "x(L6) is mutable."],
        &["x(L2)", "shadows"],
    );
    for (line, decl) in [(4, 3), (8, 6)] {
        let arrow = mark(&d, &format!("x@b3_p1>x@b3_p0@L{line}:arrow:move"));
        both(
            arrow,
            &[&format!("move from x(L{decl}) to x(L2)")],
            &["move from x to x"],
        );
    }
}

#[test]
fn captured_predecessor_and_outer_result_are_in_different_mir_bodies() {
    let src = "fn f(mut a: String) {
    let mut run = || {
        a.clear();
        let a = \"hi\";
        let n = a.len();
    };
    let a = \"abc\";
    run();
    let y = a.len();
}
";
    compile(src, None);
    let svg = draw("shadowcap", src);
    let d = Document::parse(&svg).unwrap();
    let inner = "a₂@b4_p1@L6:dot:ref_go_out_of_scope";
    let outer = "a₂@b3_p0@L10:dot:ref_go_out_of_scope";
    assert_eq!(header(&d, inner).text(), header(&d, outer).text());
    both(
        header(&d, inner),
        &["a₂(L4) shadows the captured a."],
        &["(L7)"],
    );
    both(
        header(&d, outer),
        &["a₂(L7) shadows a."],
        &["(L4)", "captured"],
    );
    for (id, label, other) in [(inner, "a₂(L4)", "(L7)"), (outer, "a₂(L7)", "(L4)")] {
        both(mark(&d, id), &[label, "scope"], &[other]);
    }
}

#[test]
fn sibling_references_keep_scope_notes_and_bracket_permissions() {
    let source = "fn f(a: i32, b: i32, flag: bool) {
    if flag {
        let r = &a;
        drop(*r);
    } else {
        let r = &b;
        drop(*r);
    }
}
";
    compile(source, None);
    let svg = draw("sibling_holders", source);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:r"),
        &["r on L3 is immutable.", "r on L6 is immutable."],
        &[],
    );
    for (start, source, other) in [(3, "a", 6), (6, "b", 3)] {
        let end = start + 1;
        both(
            mark(&d, &format!("r@L{start}-{end}:bracket:partial_privilege")),
            &[
                &format!("r on L{start} is an immutable reference to {source}."),
                &format!("read {source} through r"),
            ],
            &[&format!("L{other}")],
        );
        both(
            mark(&d, &format!("r@L{}:dot:ref_go_out_of_scope", end + 1)),
            &["scope", &format!("L{start}")],
            &[&format!("L{other}")],
        );
    }
}

#[test]
fn ref_mut_does_not_make_the_binding_mutable() {
    let source = "fn f(x: i32, mut y: i32) {
    let ref mut x = y;
    *x += 2;
}
";
    compile(source, None);
    compile(
        &source.replace(
            "    *x += 2;",
            "    let mut z = 1;\n    x = &mut z;\n    *x += 2;",
        ),
        Some("E0384"),
    );
    let svg = draw("ref_mut_binding", source);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:x₂"),
        &[
            "mutable reference",
            "through x₂",
            "can’t reassign x₂",
            "shadows x on L2",
        ],
        &["new immutable variable", "can reassign x₂"],
    );
}

#[test]
fn mutable_reference_brackets_follow_storage_across_pattern_kinds() {
    // No printable access on either center stroke. Rustc's MIR stores
    // the payload of o in _11 (ends L9) and the next item in _41
    // (ends L14). Reassignment fails for each even though push works.
    let source = include_str!("../../../rustviz-plugin/tests/known_bugs/1681_reused_element.rs");
    compile(source, None);
    for action in ["e.push('x');", "e.push('z');"] {
        let changed = source
            .replacen(
                "fn main() {",
                "fn main() {\n    let mut other = String::new();",
                1,
            )
            .replace(action, &format!("e = &mut other;\n        {action}"));
        compile(&changed, Some("E0384"));
    }
    let svg = draw("distinct_holders", source);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:e"),
        &[
            "e on L7 holds a mutable reference.",
            "e on L12 holds a mutable reference.",
            "through",
            "can’t reassign e.",
        ],
        &["can reassign e."],
    );
    for (line, peer) in [(7, 12), (12, 7)] {
        let bracket = format!("e@L{line}-{}:bracket:full_privilege", line + 1);
        let other = format!("L{peer}");
        both(
            mark(&d, &bracket),
            &[&format!("e on L{line} is a mutable reference.")],
            &[&other],
        );
        let exit = format!("e@L{}:dot:ref_go_out_of_scope", line + 2);
        both(mark(&d, &exit), &["scope", &format!("L{line}")], &[&other]);
    }
}

#[test]
fn nested_branch_tracks_the_binding_in_its_enclosing_match_arm() {
    // HIR branch 73 in apply is inside only the scope of pat 67 on
    // L79. Both _26 = &_19 and _0 = move _19 refer to that name.
    let src = include_str!("../../../rustviz-plugin/tests/shapes/v13_s39_big150.rs");
    let svg = draw("name_in_arm", src);
    let d = Document::parse(&svg).unwrap();
    for (lines, arm) in [("80-81", "if"), ("82-84", "else")] {
        let id = format!("name@b15_p3@L{lines}:branch_line:full_privilege");
        let node = mark(&d, &id);
        both(
            header(&d, &id),
            &["name on L71", "name on L75", "name on L79"],
            &[],
        );
        for suffix in ["", "/side1", "/side2"] {
            let path = mark(&d, &format!("{id}{suffix}"));
            assert_eq!(node.attribute("data-hash"), path.attribute("data-hash"));
            both(
                path,
                &["name(L79)", &format!("the {arm} branch")],
                &["L71", "L75"],
            );
        }
    }
}

#[test]
fn an_or_pattern_and_another_arm_have_two_canonical_declarations() {
    // The two patterns bind the same _6. The later Some binds _11.
    let src = r#"fn f(x: String, a: Result<String, String>, b: Option<String>) {
    match a {
        Ok(x) | Err(x) => {
            drop(x);
        }
    }
    if let Some(mut x) = b {
        x.clear();
    }
    drop(x);
}
"#;
    compile(
        &src.replace(
            "drop(x);\n        }",
            "x.clear();\n            drop(x);\n        }",
        ),
        Some("E0596"),
    );
    compile(
        &src.replace("x.clear();", "x = String::new();\n        x.clear();"),
        None,
    );
    let svg = draw("alternate_patterns", src);
    let d = Document::parse(&svg).unwrap();
    let n = mark(&d, "hdr:x₂");
    for key in [replay::TEXT, replay::BRIEF] {
        let text = n.attribute(key).unwrap();
        assert_eq!(text.matches("shadows x.").count(), 2, "{text}");
    }
    both(
        n,
        &[
            "x₂(L3) shadows x. It’s a new immutable",
            "x₂(L7) shadows x. It’s a new mutable",
        ],
        &[":C"],
    );
    both(
        mark(&d, "x₂>drop@L4:arrow:move"),
        &["from x₂(L3) to drop"],
        &["L7"],
    );
    both(mark(&d, "b>x₂@L7:arrow:move"), &["to x₂(L7)"], &["L3"]);
}

#[test]
fn shared_brackets_keep_both_the_holder_and_its_lender() {
    let src = r#"fn f(flag: bool) {
    if flag {
        let a = 1;
        let r = &a;
        drop(*r);
    } else {
        let a = 2;
        let r = &a;
        drop(*r);
    }
}
"#;
    compile(src, None);
    let svg = draw("shared_lenders", src);
    let d = Document::parse(&svg).unwrap();
    for (line, peer) in [(4, 8), (8, 4)] {
        let n = mark(
            &d,
            &format!("r@L{line}-{}:bracket:partial_privilege", line + 1),
        );
        let r = format!("r on L{line}");
        let a = format!("a(L{})", line - 1);
        both(
            n,
            &[
                &format!("{r} is an immutable reference to {a}."),
                &format!("read {a} through {r}"),
            ],
            &[&format!("L{peer}"), &format!("L{}", peer - 1)],
        );
    }
}

const TWO_GENERATIONS: &str = r#"fn f(x: &str, choose: bool) {
    let x = if choose {
        let mut x = x.to_owned();
        let x = &mut x;
        x.push('!');
        x.len()
    } else {
        let mut x = String::new();
        let mut x = &mut x;
        x.push_str("h");
        x.len()
    };
    let _ = x + 1;
}
"#;

#[test]
fn two_generations_of_shadow_headers_keep_their_immediate_predecessor() {
    let src = TWO_GENERATIONS;
    for (before, error) in [
        ("x.push('!');", Some("E0384")),
        ("x.push_str(\"h\");", None),
    ] {
        let edit =
            format!("{before}\n        let mut more = String::new();\n        x = &mut more;");
        compile(&src.replace(before, &edit), error);
    }
    let svg = draw("shadow_generations", src);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:x₃"),
        &[
            "x₃(L4) shadows x₂(L3).",
            "can’t reassign x₃(L4).",
            "x₃(L9) shadows x₂(L8).",
            "can reassign x₃(L9).",
        ],
        &["x₃(L4) shadows x₂(L8)", "x₃(L9) shadows x₂(L3)", "x₂(L2)"],
    );
    for (end, holder, peer) in [(6, 4, 9), (11, 9, 4)] {
        both(
            mark(&d, &format!("x₃>x₂@b3_p1@L{end}:arrow:mutable_die")),
            &[
                &format!(
                    "mutable borrow of x₂(L{}) created for x₃(L{holder}) ends",
                    holder - 1
                ),
                "len",
            ],
            &[&format!("x₃(L{peer})"), &format!("x₂(L{})", peer - 1)],
        );
    }
}

#[test]
fn three_bindings_on_one_row_keep_the_direction_of_each_move() {
    // First character of each identifier, including the one after mut.
    let src = r#"fn f(s: String, c: bool) {
    let s = if c { let s = s; s } else { let mut s = s.clone(); s.push('q'); s };
    drop(s);
}
"#;
    compile(src, None);
    let svg = draw("one_row_transfers", src);
    let d = Document::parse(&svg).unwrap();
    for (col, handle, other) in [(24, 1, 50), (50, 2, 24)] {
        let a = mark(&d, &format!("s₂@b3_p{handle}>s₂@b3_p0@L2:arrow:move"));
        both(
            a,
            &[&format!("move from s₂(L2:C{col}) to s₂(L2:C9)")],
            &["from s₂(L2:C9)", &format!("C{other}")],
        );
    }
}

#[test]
fn two_closures_capture_their_own_sibling_binding() {
    // Both closure bodies store msg in field 0 of _1. Their debug
    // projections refer to different parent declarations.
    let src = r#"fn f(flag: bool) {
    let read = if flag {
        let msg = String::from("left");
        Box::new(move || msg.len()) as Box<dyn Fn() -> usize>
    } else {
        let msg = String::from("right");
        Box::new(move || msg.len())
    };
    let n = read();
}
"#;
    compile(src, None);
    let svg = draw("sibling_captures", src);
    let d = Document::parse(&svg).unwrap();
    for (line, peer) in [(3, 6), (6, 3)] {
        let dot = mark(
            &d,
            &format!("msg@L{}:dot:move+closure_body_borrow", line + 1),
        );
        both(
            dot,
            &[&format!("captured msg(L{line})"), "len", "ends", "moved"],
            &[&format!("L{peer}")],
        );
        let arrow = mark(&d, &format!("msg>Box::new@L{}:arrow:move", line + 1));
        both(
            arrow,
            &["move from msg", "Box::new", &format!("L{line}")],
            &[&format!("L{peer}")],
        );
    }
}

// The action can point to its declaration inline or in a second
// sentence on this target. Keep the line tied to the actual participant.
fn participant(n: roxmltree::Node<'_, '_>, label: &str, line: usize, other: usize) {
    for attr in [replay::TEXT, replay::BRIEF] {
        let q = n.attribute(attr).unwrap();
        let names = |row| {
            [
                format!("{label}(L{row})"),
                format!("{label} was declared on L{row}."),
                format!("{label} from L{row}."),
                format!("{label} on L{row} "),
            ]
            .iter()
            .any(|s| q.contains(s))
        };
        assert!(
            names(line) && !names(other),
            "{attr} expected {label} from L{line} in {q}"
        );
    }
}

#[test]
fn element_store_names_the_array_that_supplied_the_element() {
    // _11 = move _5[0 of 2]. The later a is _14.
    let svg = draw(
        "array_input",
        include_str!("../../../rustviz-plugin/tests/p4_array_branch.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let dot = mark(&d, "s@L6:dot:acquire");
    both(dot, &["When cond is true", "moved from a[0]"], &[]);
    participant(dot, "a", 3, 10);
}

#[test]
fn projected_moves_keep_the_box_in_the_correct_result_arm() {
    // p is _4 in Ok and _7 in Err. x and y receive field 0 of
    // the corresponding pointee.
    let svg = draw(
        "box_input",
        include_str!("../../../rustviz-plugin/tests/scope_drop_review.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    for (dest, arm, line, other) in [("x", "Ok", 39, 43), ("y", "Err", 43, 39)] {
        let dot = mark(&d, &format!("{dest}@L{}:dot:acquire", line + 1));
        both(
            dot,
            &[&format!("In the {arm} arm"), "moved from p.take"],
            &[],
        );
        participant(dot, "p", line, other);
    }
}

#[test]
fn a_raised_call_and_its_dot_have_their_own_binding_evidence() {
    // _13 = &_9 in the Left arm, _25 = &_21 in the Right arm.
    let svg = draw(
        "raised_call",
        include_str!("../../../rustviz-plugin/tests/typed_loan_holders.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    for (line, peer, arm) in [(33, 34, "Left"), (34, 33, "Right")] {
        let call = mark(&d, &format!("value@L{line}:call:pass_by_static_reference"));
        both(
            call,
            &[
                &format!("In the {arm} arm"),
                "println! borrows value immutably",
            ],
            &[],
        );
        participant(call, "value", line, peer);
        let dot = d
            .descendants()
            .find(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(&format!("value@L{line}:dot:")))
            })
            .unwrap();
        participant(dot, "value", line, peer);
    }
}

#[test]
fn an_unused_reference_at_borrow_end_is_the_one_in_this_arm() {
    // _9 and _11 are distinct bindings in the two tuple patterns.
    let svg = draw(
        "unused_arm",
        include_str!("../../../rustviz-plugin/tests/arm_local_ref_caller_end_1502.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let end = mark(&d, "o@L12:dot:static_reacquire");
    both(
        end,
        &["(Some, Some) arm", "immutable borrow of o ends", "x unused"],
        &[],
    );
    participant(end, "x", 12, 9);
}

#[test]
fn a_reborrow_line_and_the_declaration_of_its_holder_are_different() {
    // n is _14 in the loop. The same spelling in map_or belongs
    // to an argument of the closure, a different body.
    let svg = draw(
        "cursor_holder",
        include_str!("../../../rustviz-plugin/tests/cursor_as_mut_main_2023.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let end = mark(&d, "head@L10:dot:mutable_reacquire");
    both(
        end,
        &[
            "ends for None and continues for Some",
            "L9",
            "reborrow through n",
            "ends here",
        ],
        &[],
    );
    participant(end, "n", 7, 11);
}

#[test]
fn a_carrier_is_separate_from_a_later_closure_parameter() {
    // _2 is a Holder built with &_1 here. _2 in the closure
    // is an argument. Do not look up the local without its body.
    let svg = draw(
        "field_carrier",
        include_str!("../../../rustviz-plugin/tests/struct_ref_field_param_moved_1506.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let stroke = mark(&d, "s@b18_p0@L52-53:line:partial_privilege");
    both(stroke, &["borrowed", "through w"], &[]);
    participant(stroke, "w", 52, 54);
    both(
        mark(&d, "hdr:w@b18_p0.r"),
        &["w.r", "L52", "field"],
        &["L54"],
    );
    both(mark(&d, "hdr:w@b21_p1"), &["Parameter w", "L54"], &["L52"]);
}

#[test]
fn the_field_at_borrow_end_belongs_to_the_original_struct() {
    // w on L30 is _38. The arguments of both closures are _2
    // in their own bodies.
    let svg = draw(
        "component_end",
        include_str!("../../../rustviz-plugin/tests/ctor_literals_768.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let end = mark(&d, "s@L41:dot:static_reacquire");
    both(
        end,
        &[
            "borrow of s for w.a ends",
            "map",
            "Some payload of b",
            "println!",
        ],
        &["L43"],
    );
    participant(end, "w", 30, 41);
}

#[test]
fn the_else_block_is_disjoint_from_the_success_scope_of_a_let_chain() {
    // Debug _4 has the same root scope as _6, which shadows it in
    // the chain. Only _4 belongs with the else block's _14. The HIR
    // scopes of these two declarations are disjoint.
    let src = "fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a && let Some(mut x) = b && x.len() > 0 {
        x.clear();
        drop(x);
    } else {
        let x = String::new();
        drop(x);
    }
}
";
    compile(src, None);
    compile(
        &src.replace(
            "let x = String::new();",
            "x.clear(); let x = String::new();",
        ),
        Some("E0425"),
    );
    compile(&src.replace("Some(mut x)", "Some(x)"), Some("E0596"));
    let svg = draw("shadow_chain", src);
    let d = Document::parse(&svg).unwrap();
    let shared = header(&d, "x@L2:dot:acquire");
    assert_eq!(shared, header(&d, "x@L6:dot:acquire"));
    both(
        shared,
        &["x on L2 is immutable.", "x on L6 is immutable."],
        &["x on L2 is mutable.", "x₂"],
    );
    both(
        mark(&d, "hdr:x₂"),
        &["x₂ shadows x(L2).", "new mutable variable named x"],
        &["x(L6)", "immutable"],
    );
    participant(mark(&d, "x@L7:dot:move"), "x", 6, 2);
}

#[test]
fn a_reborrow_after_a_copy_names_the_binding_that_supplied_the_temporary() {
    // In the wildcard arm, bb4[4] copies _8 into _7, _8 dies, and
    // bb4[6] assigns &(*_7) to _5. The first arm's _6 is unrelated.
    let svg = draw(
        "reborrow_copy",
        include_str!("../../../rustviz-plugin/tests/branch_local_ref_value_1453.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let new = mark(&d, "y@L17:dot:staged_init+static_borrow");
    both(
        new,
        &["For values other than 0", "value behind r", "y"],
        &[],
    );
    participant(new, "r", 16, 12);
    let source = mark(&d, "r@L17:dot:duplicate+hold_end+static_lend");
    participant(source, "r", 16, 12);
    participant(mark(&d, "y@L13:dot:staged_init"), "r", 12, 16);
}

#[test]
fn a_guard_slot_belongs_to_its_pattern_even_when_two_arms_bind_s() {
    // The debug entries for _7 and _6 have the same identifier. The
    // former is RefForGuard(_6), and the unguarded arm uses _12.
    let svg = draw(
        "separate_guard",
        include_str!("../../../rustviz-plugin/tests/shapes/v13_s09_guard_move.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let guard = mark(&d, "opt@L10:dot:static_lend+static_reacquire+move");
    both(guard, &["guard", "for s", "reassignment"], &[]);
    participant(guard, "s", 10, 11);
}

#[test]
fn a_numbered_guard_binding_is_distinct_from_the_outer_local() {
    // _6 is RefForGuard(_5). Neither the original n (_1) nor the
    // second Some pattern supplies the guard's candidate.
    let svg = draw(
        "numbered_guard",
        include_str!("../../../rustviz-plugin/tests/shadow_match_arm.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    let guard = mark(&d, "opt@L9:dot:static_reacquire+duplicate");
    both(
        guard,
        &["for n", "In this guard, n refers to n₂(L9)."],
        &["n₂(L10)"],
    );
}

#[test]
fn a_mutable_holder_names_a_lender_only_if_the_source_is_fixed() {
    // mut on the last binding is not itself a reassignment. A single
    // Rvalue::Ref and no address of its slot fix the source.
    let svg = draw("fixed_lender", TWO_GENERATIONS);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "x₃@L9-11:bracket:full_privilege"),
        &["x₃(L9) is a mutable reference to x₂(L8)."],
        &["x₂(L3)", "x₃(L4)"],
    );
    let rebind = "fn f(mut a: String, mut b: String, c: bool) {
    if c {
        let ref mut r = a;
        r.clear();
    } else {
        let mut r = &mut b;
        r.push('b');
        r = &mut a;
        r.clear();
    }
}
";
    compile(rebind, None);
    let svg = draw("rebound_reference", rebind);
    let d = Document::parse(&svg).unwrap();
    for lines in ["6-7", "8-9"] {
        both(
            mark(&d, &format!("r@L{lines}:bracket:full_privilege")),
            &["r on L6 is a mutable reference."],
            &["r on L3", "reference to b"],
        );
    }
}

#[test]
fn a_branch_in_the_initializer_precedes_the_result_even_on_the_same_line() {
    // Both x declarations occur on row two. The enclosing let's _3
    // takes its value after the branch, while _5 is the then-arm ref.
    // Declaring the outer pattern does not bind its usize inside the RHS.
    super::brief_conditions::edit(SAME_LINE, "x.len()", "let _: usize = x; x.len()", Some("E0308"));
    super::brief_conditions::edit(SAME_LINE, "drop(x);", "let _: usize = x; drop(x);", Some("E0308"));
    super::brief_conditions::edit(SAME_LINE, "let n = x + 1;", "let _: usize = x; let n = x + 1;", None);
    let svg = draw("same_line_branch", SAME_LINE);
    let d = Document::parse(&svg).unwrap();
    for (rows, occurrence, arm) in [
        ("3-4", "", "if"),
        ("6-7", "", "else"),
        ("6-7", "#2", "else"),
    ] {
        for part in ["", "/side1", "/side2"] {
            let id = format!("x₂@b3_p0@L{rows}:branch_line:full_privilege_uninit{occurrence}{part}");
            if !part.is_empty() {
                assert_eq!(mark(&d, &id).attribute("style"), Some("stroke-dasharray: 4 4;"));
            }
            let node=mark(&d,&id);
            let full="The new x₂(L2:C9) isn’t in scope until its let ends.";
            if part.is_empty() {
                let path=format!("This line tracks x₂(L2:C9) in the {arm} branch.");
                assert_eq!(node.attribute(replay::TEXT).unwrap(),format!("{full} {path}"));
                assert_eq!(node.attribute(replay::BRIEF).unwrap(),format!("x₂(L2:C9) isn’t in scope yet. {path}"));
            } else {
                both(node,&[full],&["L2:C32"]);
            }
        }
    }
}

fn branch_sources(node: roxmltree::Node<'_, '_>, paths: [(&str, &str, &str); 2]) {
    for style in [replay::TEXT, replay::BRIEF] {
        let text = node.attribute(style).unwrap();
        for (path, source, wrong) in paths {
            let clause = text
                .split(". ")
                .find(|s| s.contains(path) && s.contains("immutable reference"))
                .unwrap_or_else(|| panic!("no source for {path} in {text:?}"));
            assert!(
                clause.contains(source) && !clause.contains(wrong),
                "{text:?}"
            );
        }
    }
}

#[test]
fn both_exits_from_a_labeled_block_name_their_own_assignment_source() {
    // bb1[3] copies _10 (L26) on the break. bb2[6] reborrows
    // _11 (L29) on fall-through. Both feed _4 through _6 and _5.
    let svg = draw(
        "labeled_rhs",
        include_str!("../../../rustviz-plugin/tests/p4_result_loans.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    // (The number after `#` counts the body's observations.)
    let dot = "selected@L24:dot:delivery#";
    let id = d
        .descendants()
        .filter_map(|n| n.attribute("data-rv-id"))
        .find(|id| id.starts_with(dot))
        .unwrap();
    branch_sources(
        mark(&d, id),
        [
            ("When cond is true", "*r(L26)", "*r(L29)"),
            ("When cond is false", "*r(L29)", "*r(L26)"),
        ],
    );
}

#[test]
fn a_match_assignment_names_the_source_in_each_element_clause() {
    // In the zero arm bb35[1] takes &(*_63), the q on L27.
    // In the wildcard arm bb38[1] takes &(*_67), the q on L31.
    let svg = draw(
        "match_rhs",
        include_str!("../../../rustviz-plugin/tests/assign_branch_vec_holder_1477.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    // The old Vec is dropped at bb41[0], then bb42[0] writes the
    // result of the arm into w. No receipt belongs on the test.
    let test = mark(&d, "w@L25:dot:branch");
    for attr in [replay::TEXT, replay::BRIEF] {
        let s = test.attribute(attr).unwrap_or_default();
        assert!(!s.contains("w[0]") && !s.contains("immutable reference"), "{s}");
    }
    branch_sources(
        mark(&d, "w@L34:dot:acquire+branch_join+owner_drop_at_reassign"),
        [
            ("In the 0 arm", "*q(L27)", "*q(L31)"),
            ("For values other than 0", "*q(L31)", "*q(L27)"),
        ],
    );
}

#[test]
fn a_single_live_holder_keeps_the_column_name_with_its_own_declaration() {
    // Loan 4 puts the borrow of _1 in _17 on L17. The other arm
    // stores the borrow of _2 in _21. Each stroke has only one holder.
    let svg = draw(
        "one_holder",
        include_str!("../../../rustviz-plugin/tests/assign_branch_reborrow_holder_1482.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    for (owner, line, other) in [("a", 17, 20), ("b", 20, 17)] {
        let end = line + 1;
        let id = format!("{owner}@b3_p0@L{line}-{end}:branch_line:revoked_privilege");
        let stroke = mark(&d, &id);
        both(
            stroke,
            &[&format!("{owner} is mutably borrowed through r.")],
            &["through r("],
        );
        participant(stroke, "r", line, other);
    }
}

#[test]
fn matching_subscripts_do_not_imply_matching_types() {
    // The argument to len borrows the String through _5. The result
    // is _3, the outer binding. Reversing the annotations is E0308.
    let typed = SHADOW
        .replace(
            "        x.len()",
            "        let _: &String = x;\n        x.len()",
        )
        .replace("let n = x + 1;", "let _: usize = x;");
    compile(&typed, None);
    compile(
        &typed.replace("let _: usize", "let _: &String"),
        Some("E0308"),
    );
    let svg = draw("two_types", SHADOW);
    let d = Document::parse(&svg).unwrap();
    let arm = header(&d, "x₂@b3_p1@L5:dot:ref_go_out_of_scope");
    let result = header(&d, "x₂@b3_p0@L4:dot:staged_init");
    // The SVG attribute still contains the HTML escape for the viewer.
    both(arm, &["x₂(L3)", "type &amp;String"], &["usize", "x₂(L2)"]);
    both(
        result,
        &["x₂(L2)", "type usize"],
        &["&amp;String", "x₂(L3)"],
    );
}

#[test]
fn one_loop_heading_covers_the_read_and_end_for_the_right_y() {
    // bb56 tests the discriminant of next. Some binds _122 on L26.
    // Exhaustion leads to a different binding, _138 on L30.
    let svg = draw(
        "pass_heading",
        include_str!("../../../rustviz-plugin/tests/loop_var_name_reuse.rs"),
    );
    let d = Document::parse(&svg).unwrap();
    for (line, other, event, outcome) in [
        (26, 30, "hold_end", "gets an item"),
        (30, 26, "static_die", "runs out of items"),
    ] {
        let id = format!("y@L{}:dot:static_lend+{event}+static_reacquire", line + 1);
        let point = mark(&d, &id);
        participant(point, "y", line, other);
        for key in [replay::TEXT, replay::BRIEF] {
            let words = point.attribute(key).unwrap();
            let heading = format!("When the loop on L26 {outcome}");
            assert!(words.starts_with(&heading), "{words}");
            assert_eq!(words.matches("When the loop").count(), 1, "{words}");
            assert!(words.contains("last direct use"), "{words}");
            assert!(words.contains("immutable borrow of y ends"), "{words}");
        }
    }
}

#[test]
fn coincident_call_and_loan_dot_need_one_declaration_between_them() {
    // bb9 borrows through _11 for push. The call and its loan dot
    // have one shared hover. The short Brief call must stay a single
    // sentence so the longer interval on the dot can subsume it.
    let src = include_str!("../../../rustviz-plugin/tests/known_bugs/1681_reused_element.rs");
    let svg = draw("shared_push", src);
    let d = Document::parse(&svg).unwrap();
    let call = mark(&d, "e@L8:call:pass_by_mutable_reference");
    let dot = mark(&d, "e@L8:dot:mutable_lend+mutable_die+mutable_reacquire");
    assert_eq!(call.parent(), dot.parent());
    for (a, b) in [("x", "cx"), ("y", "cy"), ("data-hash", "data-hash")] {
        assert!(call.has_attribute(a));
        assert_eq!(call.attribute(a), dot.attribute(b));
    }
    participant(dot, "e", 7, 12);
    both(dot, &["push", "until", "last direct use"], &["L12"]);
    both(call, &["push", "*e"], &["L12"]);
    let short = call.attribute(replay::BRIEF).unwrap();
    assert_eq!(short.matches('.').count(), 1, "{short}");
    let stem = short.strip_suffix('.').unwrap();
    assert!(
        dot.attribute(replay::BRIEF)
            .unwrap()
            .contains(&format!("{stem} until return."))
    );
}

#[test]
fn a_shared_header_keeps_the_middle_mutable_arm_and_both_immutable_neighbors() {
    let src = include_str!("../../../rustviz-plugin/tests/nfix1_mixed_mut_header.rs");
    compile(&src.replace("y.push('?');", "y = String::new();"), None);
    for name in ["a", "d"] {
        let decl = format!("let y = {name};");
        compile(
            &src.replace(&decl, &format!("{decl} y = String::new();")),
            Some("E0384"),
        );
    }
    let svg = draw("mixed_mutability", src);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:y"),
        &[
            "y on L33 is immutable.",
            "y on L37 is mutable.",
            "y on L42 is immutable.",
        ],
        &["L33 is mutable.", "L37 is immutable.", "L42 is mutable."],
    );
    both(
        mark(&d, "hdr:x"),
        &["x on L21 is mutable.", "x on L25 is immutable."],
        &["L21 is immutable.", "L25 is mutable."],
    );
    both(
        mark(&d, "hdr:label₂"),
        &[
            "label₂(L7) shadows label. It’s a new immutable variable",
            "label₂(L11) shadows label. It’s a new mutable variable",
        ],
        &[
            "label₂(L7) shadows label. It’s a new mutable",
            "label₂(L11) shadows label. It’s a new immutable",
        ],
    );
}

#[test]
fn headers_with_the_same_spelling_in_two_bodies_keep_their_own_declarations() {
    // rustc reuses neither the Box storage nor the binding mode after
    // leaving the first block. Both functions also use the name b.
    let src = include_str!("../../../rustviz-plugin/tests/p4_box_join.rs");
    compile(src, None);
    let second = "let b = Box::new(String::new());";
    let rebind = format!("{second} b = Box::new(String::new());");
    compile(&src.replace(second, &rebind), Some("E0384"));
    let svg = draw("box_reuse", src);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:b@b3_p0"),
        &["b on L3 is mutable.", "b on L11 is immutable."],
        &["L18", "L23", "L11 is mutable."],
    );
    both(
        mark(&d, "hdr:b@b4_p1"),
        &["b on L18 is mutable.", "b on L23 is immutable."],
        &["L3 ", "L11", "L23 is mutable."],
    );
}

#[test]
fn an_earlier_conditional_write_is_not_permission_to_reassign_a_later_binding() {
    let src = include_str!("../../../rustviz-plugin/tests/p4_write_loan.rs");
    compile(src, None);
    compile(&src.replace("drop(x)", "x = 4; drop(x)"), Some("E0384"));
    let svg = draw("write_and_reuse", src);
    let d = Document::parse(&svg).unwrap();
    both(
        mark(&d, "hdr:x"),
        &["x on L3 is mutable.", "x on L12 is immutable."],
        &["L3 is immutable.", "L12 is mutable."],
    );
}

#[test]
fn a_guard_let_shadows_the_arm_pattern_in_the_same_debug_scope() {
    // Before this let, the x in scope belongs to Some(x) in the arm,
    // even with no earlier use of it in the guard. Both pattern bindings
    // share one MIR debug scope. A lookup in its parent sees the u32.
    for (case, condition) in [
        ("guard_first", "let Some(x) = b && x.is_empty()"),
        ("guard_last", "x.is_empty() && let Some(x) = b"),
    ] {
        let src = format!(
            "fn f(x: u32, b: Option<String>, a: Option<String>) {{
    match a {{
        Some(x) if {condition} => drop(x),
        Some(x) => drop(x),
        _ => drop(x),
    }}
}}
"
        );
        let before = |ty: &str| {
            src.replace(
                "let Some(x) = b",
                &format!("let Some(x) = {{ let _: &{ty} = &x; b }}"),
            )
        };
        compile(&before("String"), None);
        compile(&before("u32"), Some("E0308"));
        let svg = draw(case, &src);
        let d = Document::parse(&svg).unwrap();
        both(
            mark(&d, "hdr:x₃"),
            &["x₃ shadows x₂(L3).", "named x, declared on line 3."],
            &["shadows x.", "x₂(L4)"],
        );
    }
}

#[test]
fn a_later_let_in_a_guard_shadows_the_previous_link_first() {
    // A use in the second scrutinee must now see the u8 from the
    // first successful condition, not the String from the arm.
    let src = "fn f(x: u32, a: Option<String>, b: Option<u8>, c: Option<i32>) {
    match a {
        Some(x) if let Some(x) = b
            && x > 0
            && let Some(x) = c => drop(x),
        _ => drop(x),
    }
}
";
    let before = |ty: &str| {
        src.replace(
            "let Some(x) = c",
            &format!("let Some(x) = {{ let _: &{ty} = &x; c }}"),
        )
    };
    compile(&before("u8"), None);
    compile(&before("String"), Some("E0308"));
    let svg = draw("guard_chain", src);
    let d = Document::parse(&svg).unwrap();
    both(mark(&d, "hdr:x₃"), &["x₃ shadows x₂."], &["shadows x."]);
    both(
        mark(&d, "hdr:x₄"),
        &["x₄ shadows x₃."],
        &["shadows x.", "shadows x₂."],
    );
}

#[test]
fn a_copy_into_a_same_named_tuple_keeps_the_original_receiver_at_loan_end() {
    // _6 = &_1, _7 = copy _6, _4 = (move _7, const 0_i32).
    // StorageDead(_6) precedes the join. The NLL end after drop(_4)
    // is on the tuple column, but the original borrow was for _6.
    let src = "fn f(x: String, yes: bool) {
    let temp = String::new();
    let x = if yes {
        let x = &x;
        (x, 0)
    } else {
        let x = 2;
        (&temp, x)
    };
    drop(x);
}
";
    compile(src, None);
    compile(
        &src.replace("    drop(x);", "    let _: (&String, i32) = x;"),
        None,
    );
    compile(
        &src.replace("    drop(x);", "    let _: &String = x;"),
        Some("E0308"),
    );
    let svg = draw("copied_loan", src);
    let d = Document::parse(&svg).unwrap();
    let end = mark(&d, "x₂@b3_p0>x@L10:arrow:static_die");
    both(
        end,
        &["possible immutable borrow of x created for x₂(L4)"],
        &["for x₂(L3)", "for x₂(L7)"],
    );
    both(
        mark(&d, "x₂@b3_p0.0>temp@L10:arrow:static_die"),
        &["possible immutable borrow of temp"],
        &["x₂(L4)", "x₂(L7)"],
    );
}

#[test]
fn sc02_shadow_header_keeps_the_mutable_then_arm_and_the_immutable_else_arm() {
    // Independent CP71 review. MIR writes _3 = move _5 at bb2[2]
    // and _3 = move _8 at bb4[3]. Only _5 permits reassignment.
    let src = "pub fn f(y: String, k: bool) -> usize {
    let y = if k {
        let mut y = y;
        y.push('a');
        y
    } else {
        let y = y;
        y
    };
    y.len()
}
";
    compile(&src.replace("y.push('a');", "y = String::new();"), None);
    compile(
        &src.replace("let y = y;", "let y = y; y = String::new();"),
        Some("E0384"),
    );
    let svg = draw("sc02_shadow_hdr", src);
    let d = Document::parse(&svg).unwrap();
    let first = header(&d, "y₂@b3_p1@L3:dot:acquire");
    assert_eq!(first, header(&d, "y₂@b3_p1@L7:dot:acquire"));
    both(
        first,
        &[
            "y₂(L3) shadows y. It’s a new mutable variable named y.",
            "y₂(L7) shadows y. It’s a new immutable variable named y.",
        ],
        &[
            "y₂(L2)",
            "y₂(L3) shadows y. It’s a new immutable",
            "y₂(L7) shadows y. It’s a new mutable",
        ],
    );
    for (line, decl, path) in [(5, 3, "When k is true"), (8, 7, "In the else branch")] {
        let arrow = mark(&d, &format!("y₂@b3_p1>y₂@b3_p0@L{line}:arrow:move"));
        both(
            arrow,
            &[path, &format!("move from y₂(L{decl}) to y₂(L2)")],
            &["from y₂ to y₂", "from y₂(L2)"],
        );
    }
}
