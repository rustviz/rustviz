//! An early exit may share its row with a path that keeps using the
//! same local. Both statements on the dot need the exit condition.
use super::{brief_conditions::edit, render, replay, Document, Value};

fn check_exit(
    panel: &str,
    records: &[Value],
    mark: &str,
    cue: &str,
    vertex: &str,
    lines: [[String; 2]; 2],
) {
    let pair: Vec<_> = records.iter().filter(|r| r["mark"] == mark).collect();
    let [first, end] = pair.as_slice() else {
        panic!("{mark}: expected two statements")
    };
    assert_eq!(first["body"], end["body"]);
    assert!(first["arm"].is_string() && first["arm"] == end["arm"]);
    assert!(first["cue"].is_object() && first["cue"] == end["cue"]);
    assert_eq!(end["early_exits"][0][2], vertex);
    assert_eq!(end["on_exit_row"], true);
    assert_eq!(end["label"], cue);
    assert!(end["scope_anchor"].is_null(), "{mark}: {end}");
    let doc = Document::parse(panel).unwrap();
    assert_eq!(replay::audit(&doc, panel, records, records), Ok(()));
    let mut changed = records.to_vec();
    let i = changed.iter().position(|r| r["id"] == end["id"]).unwrap();
    changed[i]["scope_anchor"] = first["id"].clone();
    assert_eq!(
        replay::audit(&doc, panel, &changed, &changed),
        Err("shared conditional scope end")
    );
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    for (style, attr, [a, b]) in [
        ("explain", replay::TEXT, &lines[0]),
        ("brief", replay::BRIEF, &lines[1]),
    ] {
        assert_eq!(first[style], format!("{cue}{a}"));
        assert_eq!(end[style], format!("{cue}{b}"));
        let expected = format!("{cue}{a} {cue}{b}").replace('>', "&gt;");
        assert_eq!(dot.attribute(attr), Some(expected.as_str()), "{mark}");
    }
}

fn after_borrow(fixture: &str, row: usize, names: &[&str], cue: &str, vertex: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, records) = render(dir.path(), fixture);
    for name in names {
        let mark = format!("{name}@L{row}:dot:owner_go_out_of_scope+conditional_release");
        check_exit(
            &panel,
            &records,
            &mark,
            cue,
            vertex,
            [
                [
                    format!("the immutable borrow of {name} ends here."),
                    format!("{name} goes out of scope. Its resource is dropped."),
                ],
                [
                    format!("the immutable borrow of {name} ends."),
                    format!("{name} goes out of scope. Resource dropped."),
                ],
            ],
        );
    }
}

#[test]
fn matching_some_alone_does_not_drop_the_source() {
    // bb6 routes a residual via bb8 to the return write in bb10.
    // Its other valid leg, bb9, can use a and x on the next line.
    let src = include_str!("../../../rustviz-plugin/tests/edition2024/if_let_chain_else_try.rs");
    let line = r#"println!("{} {}", a, w);"#;
    edit(src, line, &format!("let _ = &x; {line}"), None);
    edit(src, line, &format!("drop(x); {line}"), Some("E0505"));
    after_borrow(
        "edition2024/if_let_chain_else_try",
        15,
        &["x"],
        "When matching Some and ? fails, ",
        "bb10[4]",
    );
}

#[test]
fn nested_question_retains_its_prior_comparison_in_both_statements() {
    after_borrow(
        "rv3_1935_53",
        17,
        &["v", "p"],
        "When (m.len() > 2) is false and ? fails, ",
        "bb18[4]",
    );
}

#[test]
fn failed_let_else_conditions_both_the_drop_flag_and_the_scope_end() {
    // bb59 chooses the None edge to bb62. bb63 writes the return
    // before either slot ends. Success continues past the statement.
    let dir = tempfile::tempdir().unwrap();
    let (panel, records) = render(dir.path(), "edition2024/rv3_1969_00272");
    for name in ["s2", "b"] {
        let mark = format!("{name}@L46:dot:exit_path_drop");
        check_exit(
            &panel,
            &records,
            &mark,
            "When Rust matches None, ",
            "bb63[1]",
            [
                [
                    format!(
                        "Rust checks a drop flag and drops {name} only if it still holds a value."
                    ),
                    format!("{name} goes out of scope."),
                ],
                [
                    format!("{name} dropped if initialized."),
                    format!("{name} leaves scope."),
                ],
            ],
        );
    }
}

fn jump(panel: &str, records: &[Value], mark: &str, origin: &str, prefix: &str, tail: [&str; 2]) {
    let group: Vec<_> = records.iter().filter(|r| r["mark"] == mark).collect();
    let last = group.last().unwrap();
    assert!(group.len() >= 2);
    assert_eq!(last["jump_origin"], origin);
    let doc = Document::parse(panel).unwrap();
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    for (style, attr, end) in [
        ("explain", replay::TEXT, tail[0]),
        ("brief", replay::BRIEF, tail[1]),
    ] {
        let seen = dot.attribute(attr).unwrap();
        assert_eq!(seen.matches(prefix).count(), group.len());
        assert!(seen.ends_with(end), "{seen}");
        for row in &group {
            assert_eq!(row["arm"], last["arm"]);
            assert_eq!(row["cue"], last["cue"]);
            assert!(row["scope_anchor"].is_null());
            assert!(row[style].as_str().unwrap().starts_with(prefix));
        }
    }
    let mut edited = records.to_vec();
    let index = edited.iter().position(|r| r["id"] == last["id"]).unwrap();
    edited[index]["scope_anchor"] = group[0]["id"].clone();
    assert_eq!(
        replay::audit(&doc, panel, &edited, &edited),
        Err("shared conditional scope end")
    );
}

#[test]
fn the_break_conditions_both_the_remaining_drop_and_the_storage_end() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, records) = render(dir.path(), "break_field_out_1280");
    // On c=false the same local lives beyond this point. Only bb7
    // moves l.name and thereby leaves l.bio for the drop here.
    jump(
        &panel,
        &records,
        "l@L14:dot:exit_path_move+exit_path_drop",
        "bb7[0]",
        "When c is true, ",
        [
            "When c is true, Rust drops l.bio. l.name was moved out. When c is true, l goes out of scope.",
            "When c is true, Rust drops l.bio. l.name was moved out. When c is true, l leaves scope.",
        ],
    );
    jump(
        &panel,
        &records,
        "p@L59:dot:exit_path_move+exit_path_scope_end",
        "bb7[0]",
        "When c is true, ",
        [
            "When c is true, p goes out of scope. Nothing is left to drop.",
            "When c is true, p leaves scope. Nothing dropped.",
        ],
    );
}

#[test]
fn only_the_departing_pass_retires_the_reference_on_the_if_row() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, records) = render(dir.path(), "rv3_iterator_item_1972");
    // If leave is false, bb16 borrows word again for println!.
    jump(
        &panel,
        &records,
        "word@L104:dot:static_lend+static_die+static_reacquire+exit_path_scope_end+branch_join",
        "bb15[3]",
        "When leave is true, ",
        [
            "When leave is true, word goes out of scope.",
            "When leave is true, word leaves scope.",
        ],
    );
}

#[test]
fn the_some_arm_owns_its_local_reference_through_the_last_clause() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), "c8_03_vec_get_match");
    let i = rows
        .iter()
        .position(|r| {
            r["mark"]
                .as_str()
                .is_some_and(|s| s.starts_with("third₂@L5:dot:"))
                && r["fact"]["kind"] == "StorageEnd"
        })
        .unwrap();
    let end = &rows[i];
    assert!(end["scope_anchor"].is_number());
    assert_eq!(end["arm_local_exit"], 9);
    assert_eq!(end["arm_local_exit"], end["fact"]["place"]["id"]["local"]);
    assert_eq!(end["cue"]["Enum"]["choice"]["Variant"], "Some");
    assert_eq!(end["explain"], "third₂ goes out of scope.");
    assert_eq!(end["brief"], "third₂ leaves scope.");
    let doc = Document::parse(&panel).unwrap();
    assert_eq!(replay::audit(&doc, &panel, &rows, &rows), Ok(()));
    let mut wrong = rows.clone();
    wrong[i]["arm_local_exit"] = Value::from(4);
    assert_eq!(
        replay::audit(&doc, &panel, &wrong, &wrong),
        Err("shared conditional scope end")
    );
}

#[test]
fn a_composite_path_to_an_arm_local_keeps_its_heading() {
    // Both bodies have two decisions. The residual bypasses the
    // match, and on success Pending bypasses the String binding.
    // Only Ready moves the String and later drops that local.
    let dir = tempfile::tempdir().unwrap();
    let (panel, records) = render(dir.path(), "known_bugs/1699_try_projected_place");
    let doc = Document::parse(&panel).unwrap();
    // The ? is on an earlier line, so the text only names the arm.
    let path = "In the Ready arm, ";
    for key in ["text@b6_p2@L21:dot:", "text@b7_p3@L30:dot:"] {
        let mut statements = records.iter().filter(|r| {
            r["mark"].as_str().is_some_and(|s| s.starts_with(key)) && r["fact"]["kind"] == "Drop"
        });
        let end = statements.next().unwrap();
        assert!(statements.next().is_none());
        let decisions = end["cue"]["All"].as_array().unwrap();
        assert_eq!(decisions.len(), 2);
        assert_eq!(decisions[0][2]["Enum"]["choice"], "Continue");
        assert_eq!(decisions[1][2]["Enum"]["choice"]["Variant"], "Ready");
        assert!(end["scope_anchor"].is_null());
        assert_eq!(end["label"], path);
        let mark = doc.descendants().find(|n| n.attribute("data-rv-id")
            .is_some_and(|name| name.starts_with(key))).unwrap();
        for (style, attr, detail) in [
            ("explain", replay::TEXT, "Its resource is dropped."),
            ("brief", replay::BRIEF, "Resource dropped."),
        ] {
            let expected = format!("{path}text goes out of scope. {detail}");
            assert_eq!(end[style], expected);
            let words = mark.attribute(attr).unwrap();
            assert!(words.ends_with(&expected));
            assert!(!words.contains("? succeeds"), "{words}");
        }
    }
}

#[test]
fn a_copy_on_a_dedicated_return_row_shares_its_condition() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), "c4_09_first_word_str");
    let mark = "i@L5:dot:duplicate+exit_path_scope_end";
    let group: Vec<_> = rows.iter().enumerate().filter(|(_, r)| r["mark"] == mark).collect();
    let [(_, copy), (i, end)] = group.as_slice() else { panic!("return copy and retirement") };
    assert_eq!(copy["fact"]["source"], end["fact"]["place"]);
    assert_eq!(copy["id"], end["scope_anchor"]);
    assert_eq!(end["early_exits"][0][2], "bb13[3]");
    assert_eq!(end["return_operand"]["test_row"], 4);
    assert_eq!(end["return_operand"]["split"], "bb10[8]");
    assert_eq!(end["return_operand"]["entry"], "bb12[0]");
    assert_eq!(end["return_operand"]["copy"], "bb12[7]");
    assert_eq!(end["return_operand"]["end"], "bb13[8]");
    let doc = Document::parse(&panel).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(mark)).unwrap();
    assert_eq!(dot.attribute(replay::TEXT),
        Some("When item == b' ', this copies the value in i. i goes out of scope."));
    assert_eq!(dot.attribute(replay::BRIEF), Some("When item == b' ', copy from i. i leaves scope."));
    assert_eq!(replay::audit(&doc, &panel, &rows, &rows), Ok(()));
    for name in ["test_row", "split", "entry", "copy", "write", "end"] {
        let mut bad = rows.clone();
        bad[*i]["return_operand"][name] = if name == "test_row" {
            Value::from(5)
        } else {
            Value::from("bb1[0]")
        };
        assert_eq!(replay::audit(&doc, &panel, &bad, &bad), Err("shared conditional scope end"), "{name}");
    }
}

#[test]
fn the_comparison_row_can_also_continue_without_retiring_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let src = include_str!("../../../rustviz-plugin/tests/book/c4_09_first_word_str.rs");
    let folded = src.replace("{\n            return ", "{ return ");
    assert_ne!(folded, src);
    let (panel, log) = super::render_source(dir.path(), "comparison and return", &folded, false);
    let rows = log["records"].as_array().unwrap();
    check_exit(
        &panel,
        rows,
        "i@L4:dot:duplicate+exit_path_scope_end",
        "When item == b' ', ",
        "bb13[3]",
        [
            ["this copies the value in i.".to_owned(), "i goes out of scope.".to_owned()],
            ["copy from i.".to_owned(), "i leaves scope.".to_owned()],
        ],
    );
}

#[test]
fn a_drop_on_the_same_row_as_a_short_circuit_break_names_the_jump() {
    let src = "fn run(a: bool, b: bool, mut v: Vec<Option<String>>) {
    while let Some(x) = v.pop() {
        let seen = &x; let _ = seen;
        if a && b { break; }
        drop(x);
    }
    drop(v);
}
";
    // Falling through that same row can still use x. On the other
    // path the break itself retires x and its stored Option.
    edit(src, "drop(x);", "let _ = &x; drop(x);", None);
    edit(src, "drop(x);", "drop(x); drop(x);", Some("E0382"));
    let dir = tempfile::tempdir().unwrap();
    let (panel, log) = super::render_source(dir.path(), "short circuit break", src, false);
    let rows = log["records"].as_array().unwrap();
    let mark = "x@L4:dot:exit_path_drop";
    let i = rows.iter().position(|r| r["mark"] == mark).unwrap();
    let r = &rows[i];
    assert_eq!(r["fact"]["kind"], "Drop");
    assert_eq!(r["fact"]["place"]["id"]["local"], 9);
    assert_eq!(r["jump_origin"], "bb7[0]");
    assert_eq!(r["witness"], "Point(At(bb7[5]))");
    assert_eq!(r["jump_here"], serde_json::json!([4,"break"]));
    let doc = Document::parse(&panel).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(mark)).unwrap();
    for (style, attr, expected) in [
        ("explain", replay::TEXT, "On the break at L4, x goes out of scope. Its resource is dropped."),
        ("brief", replay::BRIEF, "On the break at L4, x goes out of scope. Resource dropped."),
    ] {
        assert_eq!(r[style], expected);
        assert_eq!(dot.attribute(attr), Some(expected));
    }
    assert!(rows.iter().any(|r| r["mark"]=="seen@L6:dot:ref_go_out_of_scope"
        && r["jump_origin"]=="bb7[0]" && r["brief"]=="On the break at L4, seen leaves scope."));
    assert_eq!(replay::audit(&doc, &panel, rows, rows), Ok(()));
    for change in [serde_json::json!([5,"break"]), serde_json::json!([4,"continue"])] {
        let mut bad = rows.clone();
        bad[i]["jump_here"] = change;
        assert_eq!(replay::audit(&doc, &panel, &bad, &bad), Err("invalid same-row jump"));
    }
}
