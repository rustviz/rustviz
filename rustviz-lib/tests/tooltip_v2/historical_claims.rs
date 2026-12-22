//! Claims recovered from the independent reviews. Check what rustc
//! accepts and what a student can read on the corresponding drawing.
use super::{brief_conditions::edit, render, render_source, replay, Document};

#[test]
fn the_fallback_can_supply_the_reborrowed_reference() {
    let src =
        "fn f(o: Option<&mut String>) -> usize {\n    o.unwrap_or(&mut String::new()).len()\n}\n";
    let named = "fn f(o: Option<&mut String>) -> usize {
        let mut fallback = String::new();
        let selected = o.unwrap_or(&mut fallback);
        selected.len()
    }";
    edit(
        named,
        "selected.len()",
        "let n = selected.len(); fallback.clear(); n",
        None,
    );
    edit(
        named,
        "selected.len()",
        "fallback.clear(); selected.len()",
        Some("E0499"),
    );
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "temporary_fallback", src, false);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["callee"] == "unwrap_or" && r["fact"]["receiver"] == "len")
        .unwrap();
    // The normal result of bb1[2] is reborrowed at bb2[0].
    // Either operand of unwrap_or can supply that reference.
    assert_eq!(r["witness"], "Edge(bb1[2], bb2[0])");
    assert_eq!(r["fact"]["mode"]["Reborrow"]["source"]["name"], "o");
    assert_eq!(r["explain"], "len reborrows unwrap_or’s result immutably.");
    assert_eq!(
        r["brief"],
        "Immutable reborrow of unwrap_or’s result for len."
    );
    let doc = Document::parse(&panel).unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        assert!(doc
            .descendants()
            .filter_map(|n| n.attribute(attr))
            .all(|s| !s.contains("unwrap_or’s result for o")));
    }
}

#[test]
fn unused_self_is_a_description_of_the_body() {
    let src = "struct Guard(u8);\nimpl Drop for Guard {\n    fn drop(&mut self) {}\n}\n";
    edit(src, "self) {}", "self) { self.0 += 1; }", None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "unused_drop_input", src, false);
    let doc = Document::parse(&svg).unwrap();
    let dot = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|s| s.starts_with("self@L3:dot:"))
        })
        .unwrap();
    assert_eq!(dot.attribute(replay::TEXT),Some("self receives a mutable reference from the caller. This function returns without using the caller’s reference in self."));
    assert_eq!(
        dot.attribute(replay::BRIEF),
        Some("self receives a mutable reference. self isn’t used.")
    );
}

#[test]
fn default_method_can_return_without_using_its_receiver() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), "c10_04_trait_default");
    let mark = "self@L4:dot:ref_go_out_of_scope";
    let r = rows.iter().find(|r| r["mark"] == mark).unwrap();
    assert_eq!(r["fact"]["boundary"], "Unused");
    assert!(r["evidence"].as_str().unwrap().contains("no var_used_at"));
    let doc = Document::parse(&panel).unwrap();
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    assert_eq!(
        dot.attribute(replay::TEXT),
        Some("This function returns without using the caller’s reference in self.")
    );
    assert_eq!(dot.attribute(replay::BRIEF), Some("self isn’t used."));
}

#[test]
fn the_borrow_in_an_or_pattern_can_come_from_either_field() {
    let src = r#"fn f(mut pair: (Option<String>, Option<String>)) {
    match pair {
        (Some(ref mut s), None) | (None, Some(ref mut s)) => {
            s.push('!');
        }
        _ => {}
    }
}
"#;
    let call = "s.push('!');";
    for subject in ["pair", "pair.0", "pair.1"] {
        edit(
            src,
            call,
            &format!("let _read = &{subject}; {call}"),
            Some("E0502"),
        );
        edit(src, call, &format!("{call} let _read = &{subject};"), None);
    }
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "choice_borrow", src, false);
    let records = side["records"].as_array().unwrap();
    let mark = "pair@L3-4:branch_line:revoked_privilege";
    let doc = Document::parse(&panel).unwrap();
    let n = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    assert_eq!(n.attribute(replay::TEXT), Some("s mutably borrows the String in pair.0 or pair.1. You can’t use pair as a whole during this borrow."));
    assert_eq!(
        n.attribute(replay::BRIEF),
        Some("s borrows from pair.0 or pair.1 mutably. No whole-pair use.")
    );
    let i = records.iter().position(|r| r["mark"] == mark).unwrap();
    let choices = &records[i]["pattern_loan"];
    assert_eq!(choices["join"], "bb8[0]");
    for (field, issue) in ["bb7[1]", "bb6[1]"].into_iter().enumerate() {
        let q = &choices["alternatives"][field];
        assert_eq!(q["issue"], issue);
        assert_eq!(q["source"]["id"]["projection"][0]["field"], field);
        assert_eq!(q["receiver"]["name"], "s");
    }
    assert_eq!(replay::audit(&doc, &panel, records, records), Ok(()));
    for change in ["receiver", "source", "index", "path", "region", "name", "missing"] {
        let mut wrong = records.clone();
        let pair = &mut wrong[i]["pattern_loan"]["alternatives"];
        match change {
            "receiver" => pair[1][change]["id"]["local"] = 7.into(),
            "path" => pair[0]["source"]["id"]["projection"][1]["downcast"] = 0.into(),
            "region" => pair[0]["region"] = 99.into(),
            "name" => {
                for field in 0..2 {
                    pair[field]["receiver"]["name"] = "other".into();
                }
            }
            "missing" => wrong[i]["pattern_loan"] = super::Value::Null,
            _ => pair[1][change] = pair[0][change].clone(),
        }
        assert_eq!(
            replay::audit(&doc, &panel, &wrong, &wrong),
            Err("different disjunctive borrow")
        );
    }
}

fn pending_type(
    svg: &str,
    records: &[super::Value],
    name: &str,
    first: u64,
    last: u64,
    count: usize,
    string: bool,
) {
    let doc = Document::parse(svg).unwrap();
    let examples = records.iter().enumerate().filter(|(_, r)| {
        r["fact"]["kind"] == "ReferenceType" && r["fact"]["place"]["name"] == name
    });
    let mut pending = 0;
    let mut after = 0;
    for (i, record) in examples {
        let mark = record["mark"].as_str().unwrap();
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        let mut wrong = records.to_vec();
        let check = |key: &str, attr: &str, expected: String| {
            assert_eq!(record[key], expected, "{mark}");
            assert_eq!(
                n.attribute(attr),
                Some(replay::escape(&expected).as_str()),
                "{mark}"
            );
        };
        if mark.starts_with(&format!("{name}@L{last}-{}:line:", last + 1)) {
            after += 1;
            assert!(record["pending_reference"].is_null());
            for (key, attr) in [("explain", replay::TEXT), ("brief", replay::BRIEF)] {
                check(key, attr, format!("{name} is an immutable reference."));
            }
            wrong[i]["pending_reference"] =
                serde_json::json!({"first":first, "last":last, "str_slice":string});
        } else {
            pending += 1;
            assert!(mark.contains(":branch_line:"), "{mark}");
            let (a, b) = if string {
                let t = format!("Once bound, {name} holds &str.");
                (t.clone(), t)
            } else {
                (format!("The value for {name} is an immutable reference. {name} isn’t in scope until the let ends."),
                 format!("Immutable reference for {name}. {name} isn’t in scope yet."))
            };
            check("explain", replay::TEXT, a);
            check("brief", replay::BRIEF, b);
            assert_eq!(
                record["pending_reference"],
                serde_json::json!({"first":first, "last":last, "str_slice":string})
            );
            wrong[i]["pending_reference"]["last"] = first.into();
        }
        assert_eq!(
            replay::audit(&doc, svg, &wrong, &wrong),
            Err("reference outside initializer")
        );
    }
    assert_eq!((pending, after), (count, 1));
    assert_eq!(replay::audit(&doc, svg, records, records), Ok(()));
}

#[test]
fn c6_10_four_arm_segments_precede_the_binding() {
    let src = include_str!("../../../rustviz-plugin/tests/book/c6_10_match_guard.rs");
    edit(
        src,
        r#""zero""#,
        r#"{ let _: &str = msg; "zero" }"#,
        Some("E0425"),
    );
    edit(src, "println!", "let _: &str = msg; println!", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), "c6_10_match_guard");
    pending_type(&panel, &rows, "msg", 3, 7, 4, true);
}

#[test]
fn a_match_arm_that_returns_never_binds_the_result() {
    let src = r#"fn route(code: u16, force: bool, msg: String) -> String {
    let tag = match code {
        200..=299 if force => return format!("forced:{msg}"),
        200..=299 => "ok",
        _ => "other",
    };
    format!("{tag}:{msg}")
}
"#;
    edit(
        src,
        r#""ok""#,
        r#"{ let _: &str = tag; "ok" }"#,
        Some("E0425"),
    );
    edit(
        src,
        r#"format!("{tag}"#,
        r#"let _: &str = tag; format!("{tag}"#,
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "arm_returns", src, false);
    pending_type(
        &panel,
        side["records"].as_array().unwrap(),
        "tag",
        2,
        6,
        3,
        true,
    );
}

#[test]
fn references_to_other_types_keep_their_own_description() {
    let src = r#"fn f(n: i32) {
    let msg = match n {
        0 => "zero",
        _ => "other",
    };
    drop(msg);
}
"#;
    for (key, input, string) in [
        ("text_result", src.to_owned(), true),
        (
            "number_result",
            src.replace("\"zero\"", "&1").replace("\"other\"", "&2"),
            false,
        ),
    ] {
        edit(
            &input,
            "0 =>",
            "_ if *msg == *msg => return, 0 =>",
            Some("E0425"),
        );
        edit(&input, "drop(msg)", "let _ = msg; drop(msg)", None);
        let dir = tempfile::tempdir().unwrap();
        let (panel, side) = render_source(dir.path(), key, &input, false);
        pending_type(
            &panel,
            side["records"].as_array().unwrap(),
            "msg",
            2,
            5,
            3,
            string,
        );
    }
}

#[test]
fn the_box_that_accepts_add_is_itself_boxed() {
    let src = r#"enum Expr { Var(String), Num(i64), Add(Box<Expr>, Box<Expr>) }
fn main() {
    let e = Box::new(Box::new(Expr::Add(
        Box::new(Expr::Var(String::from("x"))),
        Box::new(Expr::Num(7)),
    )));
    drop(e);
}
"#;
    edit(src, "let e =", "let e: Box<Box<Expr>> =", None);
    edit(src, "let e =", "let e: Box<Expr> =", Some("E0308"));
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "boxed_siblings", src, false);
    let records = side["records"].as_array().unwrap();
    let i = records
        .iter()
        .position(|r| r["fact"]["variant"] == "Add")
        .unwrap();
    let target = &records[i];
    let doc = Document::parse(&panel).unwrap();
    let n = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == target["mark"].as_str())
        .unwrap();
    // bb2 and bb3 supply fields of Add in bb4. bb6 takes the Expr.
    // A different Box::new takes its resulting Box<Expr>.
    let mut members: Vec<_> = records
        .iter()
        .enumerate()
        .filter(|(_, r)| r["node"] == target["node"] && r["fact"]["kind"] == "Relay")
        .collect();
    assert_eq!(members.len(), 2);
    let (k, packed) = members.pop().unwrap();
    for (j, q) in [members[0].1, packed].into_iter().enumerate() {
        assert_eq!(q["route"][1], "bb4[1]");
        assert_eq!(q["route"][2], "bb6[1]");
        assert_eq!(q["route"][0], ["bb2[1]", "bb3[4]"][j]);
        assert_eq!(
            q["fact"]["mode"]["Packed"]["parts"][0]["Variant"]["index"],
            j
        );
        assert_eq!(q["fact"]["passed"], target["fact"]["slot"]);
    }
    for attr in [replay::TEXT, replay::BRIEF] {
        let visible = n.attribute(attr).unwrap();
        assert!(visible.contains("the first field of Add(…)"));
        assert!(visible.ends_with("The Box::new result moves into the second field of Add(…), which is passed to Box::new."),"{visible}");
        assert!(!visible.contains("the outer Box::new"));
    }
    assert_eq!(
        packed["boxed_fields"],
        serde_json::json!(["bb2[1]", "bb3[4]"])
    );
    assert_eq!(replay::audit(&doc, &panel, records, records), Ok(()));
    let mut wrong = records.clone();
    wrong[k]["fact"]["mode"]["Packed"]["parts"][0]["Variant"]["index"] = 0.into();
    assert_eq!(
        replay::audit(&doc, &panel, &wrong, &wrong),
        Err("different boxed field")
    );
    let mut wrong = records.clone();
    wrong[k]["boxed_fields"][0] = wrong[k]["boxed_fields"][1].clone();
    assert_eq!(
        replay::audit(&doc, &panel, &wrong, &wrong),
        Err("different boxed field")
    );
}

#[test]
fn the_first_try_enables_the_second_move() {
    let src = r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f(mut a: Guard, mut b: Guard, oa: Option<Guard>, ob: Option<Guard>)
    -> Option<(Guard, Guard)> {
    (a, b) = (oa?, ob?);
    Some((a, b))
}
"#;
    edit(src, "ob?", "{ let _ = &ob; ob? }", None);
    edit(src, "Some((a, b))", "drop(ob); Some((a, b))", Some("E0382"));
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "two_try_inputs", src, false);
    let mark = "ob@L5:dot:move+owner_go_out_of_scope";
    let doc = Document::parse(&svg).unwrap();
    let element = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        let words = element.attribute(attr).unwrap();
        assert_eq!(words.matches("When oa? succeeds, ").count(), 2, "{words}");
        assert_eq!(words.matches("When oa? fails, ").count(), 1, "{words}");
        assert!(!words.contains("When ? succeeds, "));
        assert!(!words.contains("When ob? succeeds, "));
    }
    let records = side["records"].as_array().unwrap();
    let mut matched = vec![];
    for q in records
        .iter()
        .filter(|r| r["mark"] == mark && r["arm"] == "bb1[3] -> bb4[0]")
    {
        let choice = &q["cue"]["Question"];
        assert_eq!(choice["prior"]["Enum"]["choice"], "Continue");
        assert_eq!(choice["call"], "bb0[6]");
        assert_eq!(choice["written"], "oa?");
        assert_eq!(choice["success"], true);
        matched.push(q["witness"].as_str().unwrap());
    }
    assert_eq!(matched, ["Point(At(bb7[4]))", "Point(At(bb7[5]))"]);
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn a_second_test_can_inspect_another_option() {
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(
        dir.path(),
        "edition2024/progen_1906_1127_01_event_on_dead_column",
    );
    let mark = "o@L6:dot:exit_path_drop";
    let doc = Document::parse(&panel).unwrap();
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(mark))
        .unwrap();
    assert_eq!(
        dot.attribute(replay::TEXT),
        Some("When o.is_some() is true and o2 matches None, o goes out of scope. Its resource is dropped.")
    );
    assert_eq!(
        dot.attribute(replay::BRIEF),
        Some("When o.is_some() is true and o2 matches None, o goes out of scope. Resource dropped.")
    );
    let i = rows.iter().position(|r| r["mark"] == mark).unwrap();
    let chain = &rows[i]["cue"]["All"];
    assert_eq!(chain[0][2]["CallTest"]["call"], "bb0[8]");
    let test = &chain[1][2]["Enum"];
    assert_eq!(test["def"], "bb2[7]");
    assert_eq!(test["source"]["local"], 10);
    assert_eq!(test["subjects"][0]["id"]["local"], 1);
    assert_eq!(test["subjects"][1]["id"]["local"], 3);
    for r in rows.iter().filter(|r| !r["cue"]["All"][1][2]["Enum"]["subjects"].is_null()) {
        let v = r["cue"]["All"][1][2]["Enum"]["choice"]["Variant"]
            .as_str()
            .unwrap();
        let path = format!("When o.is_some() is true and o2 matches {v}, ");
        assert!(r["explain"].as_str().unwrap().starts_with(&path));
        assert!(r["brief"].as_str().unwrap().starts_with(&path));
    }
    for edit in ["holder", "subject", "variant", "same local"] {
        let mut bad = rows.clone();
        let e = &mut bad[i]["cue"]["All"][1][2]["Enum"];
        match edit {
            "holder" => e["subjects"][0]["name"] = "other".into(),
            "subject" => e["subjects"][1]["name"] = "o".into(),
            "variant" => e["choice"]["Variant"] = "Some".into(),
            _ => e["subjects"][1]["id"]["local"] = 1.into(),
        }
        assert_eq!(
            replay::audit(&doc, &panel, &bad, &bad),
            Err("different match subject")
        );
    }
}

#[test]
fn conditional_and_unconditional_field_moves_finish_differently() {
    let src = r#"fn run(a: bool, b: bool, x: Option<Option<String>>, y: Option<Option<String>>) -> Option<Option<String>> {
    let pair = (x?, y?);
    if b || a {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
"#;
    edit(src, "Some(pair.1)", "let v = Some(pair.1); let _ = &pair.1; v", Some("E0382"));
    edit(src, "Some(pair.1)", "let v = Some(pair.1); let _ = &pair.0; v", Some("E0382"));
    edit(src, "Some(pair.1)", "let _ = &pair.1; Some(pair.1)", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "closing_fields", src, false);
    let rows = side["records"].as_array().unwrap();
    // Both field reads above fail after the second move. Keeping the
    // first field for conditional destruction cannot enable a read.
    let id = "pair@L6-7:line:full_privilege_uninit";
    let doc = Document::parse(&panel).unwrap();
    let n = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap();
    for side in n.descendants().filter(|q| q.has_tag_name("line")) {
        assert!(side.attribute("style").unwrap().contains("stroke-dasharray: 4 4;"));
    }
    assert!(n.descendants().any(|q| q.has_tag_name("line")));
    assert_eq!(
        n.attribute(replay::TEXT),
        Some("By the end of L6, pair.1 was moved out. pair.0 may have been moved out. You can’t use pair as a whole.")
    );
    assert_eq!(
        n.attribute(replay::BRIEF),
        Some("By the end of L6, pair.1 moved out. Possible move of pair.0. No whole use of pair.")
    );
    let i = rows.iter().position(|r| r["mark"] == id).unwrap();
    assert_eq!(rows[i]["closing_move"][1], "bb26[4]");
    assert_eq!(rows[i]["closing_move"][2], "bb27[1]");
    for index in [0, 2] {
        let mut bad = rows.clone();
        bad[i]["closing_move"][index] = 42.into();
        assert_eq!(replay::audit(&doc, &panel, &bad, &bad), Err("different outgoing state"));
    }
}

#[test]
fn a_labelled_break_can_skip_a_readable_tail() {
    let src = r#"fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let z = 'out: {
        if a != b { break 'out Some(if b && !a { x } else { y }); }
        None
    };
    drop(z);
}
"#;
    edit(src, "        None", "        let _ = (&x, &y); None", None);
    for key in ["x", "y"] {
        edit(src, "drop(z);", &format!("let _ = &{key}; drop(z);"), Some("E0382"));
    }
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "labelled_result", src, false);
    let rows = side["records"].as_array().unwrap();
    let doc = Document::parse(&panel).unwrap();
    for key in ["x", "y"] {
        let prefix = format!("{key}@L3-5:branch_line:full_privilege_uninit");
        let marks: Vec<_> = doc.descendants()
            .filter(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with(&prefix))).collect();
        // The way out leaves the line above the move: the route after it
        // and its way back into the line.
        assert_eq!(marks.len(), 2);
        for n in marks {
            let id = n.attribute("data-rv-id").unwrap();
            let i = rows.iter().position(|r| r["mark"] == id).unwrap();
            assert_eq!(n.attribute(replay::TEXT).unwrap(),
                format!("At the block’s exit, {key} may have been moved out, so you can’t read it."));
            assert_eq!(n.attribute(replay::BRIEF).unwrap(),
                format!("At the block’s exit, {key} may have moved. No read there."));
            assert_eq!(rows[i]["block_join"][3], "bb8[0]");
            let mut wrong = rows.clone();
            wrong[i]["block_join"].as_array_mut().unwrap().swap(1, 2);
            assert_eq!(replay::audit(&doc, &panel, &wrong, &wrong), Err("different outgoing state"));
        }
    }
}

#[test]
fn a_failed_guard_retires_its_reference_before_the_next_arm() {
    // The pattern creates x before the guard. Only the successful
    // edge reaches black_box. Rustc assigns both StorageDead sites
    // the same brace span, but the other arm cannot even name x.
    for (test, limit) in [
        ("a && b", "When a is true and b is false, "),
        ("b || a", "When b is false and a is false, "),
    ] {
        let src = format!(
            r#"fn run(a: bool, b: bool, slot: Option<Result<String,String>>) {{
    match slot {{
        Some(ref x) if {test} => {{
            std::hint::black_box(x);
        }}
        rest => drop(rest),
    }}
}}
"#
        );
        edit(&src, "drop(rest)", "{ let _ = x; drop(rest) }", Some("E0425"));
        edit(&src, test, &format!("{{ let _ = x; {test} }}"), None);
        let dir = tempfile::tempdir().unwrap();
        let (panel, side) = render_source(dir.path(), "guard_end", &src, false);
        let rows = side["records"].as_array().unwrap();
        let doc = Document::parse(&panel).unwrap();
        let ends: Vec<_> = rows.iter().enumerate().filter(|(_, r)| {
            r["mark"] == "x@L5:dot:ref_go_out_of_scope" && r["fact"]["kind"] == "StorageEnd"
        }).collect();
        assert_eq!(ends.len(), 2);
        assert_ne!(ends[0].1["witness"], ends[1].1["witness"]);
        let dot = doc.descendants().find(|n| {
            n.attribute("data-rv-id") == Some("x@L5:dot:ref_go_out_of_scope")
        }).unwrap();
        for (passed, head, timing) in [
            (false, "If the guard fails on L3, ", "then"),
            (true, "If the guard succeeds, ", "here"),
        ] {
            let (id, r) = ends.iter().find(|(_, r)| r["guard_exits"]["passed"] == passed).unwrap();
            for (style, attr, verb) in [
                ("explain", replay::TEXT, "goes out of scope"),
                ("brief", replay::BRIEF, "leaves scope"),
            ] {
                let phrase = format!("{head}x {verb} {timing}.");
                assert_eq!(r[style], phrase);
                assert_eq!(dot.attribute(attr).unwrap().matches(&phrase).count(), 1);
            }
            for field in ["line", "passed", "view", "success", "failure"] {
                let mut bad = rows.clone();
                bad[*id]["guard_exits"][field] = 99.into();
                assert_eq!(replay::audit(&doc, &panel, &bad, &bad), Err("different guard binding ends"));
            }
        }
        let last = rows.iter().find(|r| {
            r["fact"]["kind"] == "DirectLimit" && r["guard_exits"].is_object()
        }).unwrap();
        for style in ["explain","brief"] {
            assert!(last[style].as_str().unwrap().starts_with(limit), "{last}");
        }
    }
}

#[test]
fn a_body_return_does_not_certify_a_unique_guard_end() {
    let src = r#"fn f(a: bool, b: bool, c: bool, v: Option<String>) {
    match v {
        Some(ref x) if a && b => {
            if c { return; }
            drop(x.len());
        }
        _ => {}
    }
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "guard_extra", src, false);
    assert!(!panel.contains("If the guard fails on L"));
    assert!(side["records"].as_array().unwrap().iter().all(|r| r["guard_exits"].is_null()));
}

fn check_after_loop(panel: &str, rows: &[serde_json::Value], mark: &str, name: &str) {
    let doc = Document::parse(panel).unwrap();
    let line = doc
        .descendants()
        .find(|m| m.attribute("data-rv-id") == Some(mark))
        .unwrap();
    for (attr, tail) in [
        (replay::TEXT, "You can’t read it then."),
        (replay::BRIEF, "No read then."),
    ] {
        let phrase = format!("After the loop, Rust treats {name} as possibly moved. {tail}");
        assert_eq!(line.attribute(attr), Some(phrase.as_str()), "{mark}");
    }
    let i = rows.iter().position(|r| r["mark"] == mark).unwrap();
    assert!(rows[i]["loop_join"].is_object());
    for edit in [
        "first", "exit", "join", "other", "interval", "missing", "explain", "brief",
    ] {
        let mut bad = rows.to_vec();
        let r = &mut bad[i];
        match edit {
            "interval" => r["loop_join"]["rows"][0] = 0.into(),
            "missing" => r["loop_join"] = serde_json::Value::Null,
            "explain" | "brief" => {
                r[edit] = r[edit]
                    .as_str()
                    .unwrap()
                    .replace("After the loop", "Before the loop")
                    .into()
            }
            _ => {
                let slot = ["first", "exit", "join", "other"]
                    .iter()
                    .position(|k| *k == edit)
                    .unwrap();
                r["loop_join"]["points"][slot] = "bb987[0]".into();
            }
        }
        assert_eq!(
            replay::audit(&doc, panel, &bad, &bad),
            Err("different outgoing state"),
            "{edit}"
        );
    }
}

#[test]
fn after_loop_value_break_skips_the_return() {
    let src = r#"fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let v = loop {
        if !b { break if !a { x } else { y }; }
        return;
    };
    drop(v);
}
"#;
    edit(src, "return;", "let _ = (&x, &y); return;", None);
    for name in ["x", "y"] {
        edit(
            src,
            "drop(v);",
            &format!("let _ = &{name}; drop(v);"),
            Some("E0382"),
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "skipped_return", src, false);
    for name in ["x", "y"] {
        let mark = format!("{name}@L4-5:line:full_privilege_uninit");
        check_after_loop(&panel, side["records"].as_array().unwrap(), &mark, name);
    }
}

#[test]
fn after_loop_with_short_circuit_and_an_excluded_return_store() {
    let src = r#"fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let v = loop {
        if a && b { break if a == b { x } else { y }; }
        return;
    };
    drop(v);
}
"#;
    edit(src, "return;", "let _ = (&x, &y); return;", None);
    let dir = tempfile::tempdir().unwrap();
    let (panel, side) = render_source(dir.path(), "short_circuit_return", src, false);
    for name in ["x", "y"] {
        edit(src, "drop(v);", &format!("let _ = &{name}; drop(v);"), Some("E0382"));
        let mark = format!("{name}@L4-5:line:full_privilege_uninit");
        check_after_loop(&panel, side["records"].as_array().unwrap(), &mark, name);
    }
}

#[test]
fn after_loop_assignment_on_a_break_is_not_a_guaranteed_iteration() {
    let src = r#"fn for_loop(n: i32) {
    let mut a = Some(String::from("a"));
    if n > 1 { drop(a); }
    for _ in 0..n {
        a = Some(String::from("b"));
        break;
    }
}
fn match_arm(n: i32) {
    let mut x = Some(String::from("a"));
    match n { 1 => drop(x), _ => {} }
    for _ in 0..n {
        x = Some(String::from("b"));
        break;
    }
}
"#;
    for name in ["a", "x"] {
        let statement = format!(r#"{name} = Some(String::from("b"));"#);
        edit(
            src,
            &statement,
            &format!("{statement} let _ = &{name};"),
            None,
        );
        let tail = format!("{statement}\n        break;\n    }}");
        edit(
            src,
            &tail,
            &format!("{tail} let _ = &{name};"),
            Some("E0382"),
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), "edition2024/loop_always_breaks_1467");
    check_after_loop(&panel, &rows, "a@L19-20:line:full_privilege_uninit", "a");
    check_after_loop(
        &panel,
        &rows,
        "x@b13_p1@L149-150:line:full_privilege_uninit",
        "x",
    );
}

#[test]
fn the_slope_after_guard_cleanup_describes_the_released_owner() {
    // The else arm builds _7 at bb4[5]. Its destructor still has
    // the mutable reference at bb4[10]. The sloping piece starts
    // on the normal edge to bb5[0], after that destructor returns.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "arm_join_boundaries_1966");
    let doc = Document::parse(&svg).unwrap();
    let stem = "value@b9_p0@L14-15:branch_line:";
    let target = |id: &str| {
        let mut hits = doc.descendants().filter(|n| n.attribute("data-rv-id") == Some(id));
        let result = hits.next().unwrap_or_else(|| panic!("missing {id}"));
        assert!(hits.next().is_none());
        result
    };
    let bend = target("value@b9_p0@L15:dot:mutable_reacquire");
    let join = target("value@b9_p0@L15:dot:branch_join");
    let approach = target(&format!("{stem}revoked_privilege/line"));
    let slope = target(&format!("{stem}full_privilege/line"));
    for (coord, from, to) in [("cx", "x1", "x2"), ("cy", "y1", "y2")] {
        assert!(bend.attribute(coord).is_some());
        assert_eq!(approach.attribute(to), bend.attribute(coord));
        assert_eq!(slope.attribute(from), bend.attribute(coord));
        assert_eq!(slope.attribute(to), join.attribute(coord));
    }
    let end = rows.iter().find(|r| r["mark"] == bend.attribute("data-rv-id").unwrap()
        && r["fact"]["kind"] == "End").unwrap();
    assert_eq!(end["witness"], "Edge(bb4[10], bb5[0])");
    for suffix in ["", "/line"] {
        let prior = target(&format!("{stem}revoked_privilege{suffix}"));
        let later = target(&format!("{stem}full_privilege{suffix}"));
        assert_eq!(prior.attribute(replay::TEXT), Some("value is mutably borrowed. You can’t use it directly here."));
        assert_eq!(prior.attribute(replay::BRIEF), Some("No direct access to value."));
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(later.attribute(attr), Some("value owns its String."));
        }
    }
    let proof = rows.iter().find(|r| r["mark"] == format!("{stem}full_privilege")
        && r["fact"]["kind"] == "Access").unwrap();
    assert_eq!(proof["fact"]["place"]["id"], end["fact"]["loan"]["source"]["id"]);
    assert!(proof["witness"].as_str().unwrap().starts_with(
        "DrawnSpan { from: OnEdge(bb4[10], bb5[0]), to: [Before(bb6[0])]"
    ));
}

// Both sides of a rail and its transparent pointer area are
// independently hoverable. Read the SVG, and verify the bend before
// comparing the texts on either side with the separate MIR cuts.
fn check_bend(
    fixture: &str,
    stem: &str,
    incoming: &str,
    outgoing: &str,
    dot: &str,
    before: [&str; 2],
    after: [&str; 2],
    cut: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let (panel, rows) = render(dir.path(), fixture);
    let doc = Document::parse(&panel).unwrap();
    let node = |id: &str| {
        let mut all = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(id));
        let result = all.next().unwrap_or_else(|| panic!("missing {id}"));
        assert!(all.next().is_none());
        result
    };
    let center = |id: &str| {
        let polygon = node(id);
        let xy: Vec<_> = polygon
            .attribute("points")
            .unwrap()
            .split_whitespace()
            .map(|v| {
                let (a, b) = v.split_once(',').unwrap();
                (a.parse::<f64>().unwrap(), b.parse::<f64>().unwrap())
            })
            .collect();
        assert_eq!(xy.len(), 4);
        let mid = |a: usize, b: usize| ((xy[a].0 + xy[b].0) / 2., (xy[a].1 + xy[b].1) / 2.);
        (mid(0, 3), mid(1, 2))
    };
    let at = |id: &str| {
        let d = node(id);
        (
            d.attribute("cx").unwrap().parse::<f64>().unwrap(),
            d.attribute("cy").unwrap().parse::<f64>().unwrap(),
        )
    };
    let prev = format!("{stem}:branch_line:{incoming}");
    let next = format!("{stem}:branch_line:{outgoing}");
    let over = at(dot);
    assert_eq!(center(&prev).1, over);
    assert_eq!(center(&next).0, over);
    let join = format!("{}:dot:branch_join", dot.split_once(":dot:").unwrap().0);
    assert_eq!(center(&next).1, at(&join));
    assert_ne!(over.0, at(&join).0);
    assert!(over.1 < at(&join).1);
    for (id, expected) in [(&prev, before), (&next, after)] {
        let parts = if node(&prev).attribute("data-rv-state") == Some("revoked_privilege") {
            &["", "/line"][..]
        } else {
            &["", "/side1", "/side2"][..]
        };
        for part in parts {
            let mark = format!("{id}{part}");
            for (attr, s) in [replay::TEXT, replay::BRIEF].into_iter().zip(expected) {
                assert_eq!(node(&mark).attribute(attr), Some(s), "{fixture} {mark}");
            }
        }
    }
    let proof = rows
        .iter()
        .find(|r| r["mark"] == next && r["fact"]["kind"] == "Access")
        .unwrap();
    assert!(
        proof["witness"].as_str().unwrap().starts_with(cut),
        "{proof}"
    );
}

#[test]
fn the_slope_after_refmut_drop_does_not_keep_the_shared_loan() {
    let src = include_str!("../../../rustviz-plugin/tests/crfix3_scope_end_refcell_arms.rs");
    edit(
        src,
        "let g = c.borrow_mut();",
        "let g = c.borrow_mut(); drop(c);",
        Some("E0505"),
    );
    edit(src, "for _ in 0..2", "let c = c; for _ in 0..2", None);
    check_bend("crfix3_scope_end_refcell_arms","c@L11-13","partial_privilege","full_privilege",
        "c@L13:dot:static_reacquire",
        ["c is borrowed immutably. This borrow allows reads and calls through &amp;c. You can’t move c, assign to it or borrow it mutably.",
         "c is borrowed immutably. No move, assignment or mutable borrow."],
        ["c owns its RefCell.";2],
        "DrawnSpan { from: OnEdge(bb17[9], bb18[0]), to: [Before(bb19[0])]");
}

#[test]
fn the_slope_after_an_else_if_move_has_both_incoming_states() {
    let src = include_str!("../../../rustviz-plugin/tests/join_below_arm_on_closing_row_1374.rs");
    edit(
        src,
        "} else if d { take(s); }",
        "} else if d { take(s); } let _ = &s;",
        Some("E0382"),
    );
    check_bend(
        "join_below_arm_on_closing_row_1374",
        "s@b10_p6@L42-43",
        "full_privilege#3",
        "full_privilege_uninit",
        "s@b10_p6@L43:dot:move+branch_join",
        ["s owns its String."; 2],
        [
            "s may have been moved out on an earlier path, so you can’t read it here.",
            "s may have moved. No read here.",
        ],
        "DrawnSpan { from: Before(bb10[0]), to: [Before(bb11[0])]",
    );
}

#[test]
fn the_slope_after_clear_is_past_the_parameter_loan() {
    check_bend("known_bugs/1596_downgraded_arm_loan","text@L26-27","revoked_privilege","full_privilege#3",
        "text@L27:dot:mutable_reacquire",
        ["While the mutable borrow of text in first from L20 lasts, you can’t use text directly.",
         "During text’s mutable borrow from L20, you can’t use text directly."],
        ["text owns its String.";2],
        "DrawnSpan { from: OnEdge(bb6[3], bb7[0]), to: [Before(bb8[0])]");
}

#[test]
fn the_slope_after_see_is_past_the_immutable_reborrow() {
    check_bend(
        "edition2024/normal_fork_ends_1884",
        "s@b7_p2@L31-32",
        "partial_privilege",
        "full_privilege#3",
        "s@b7_p2@L32:dot:static_reacquire",
        [
            "While the immutable reborrow in r from L29 lasts, you can’t change *s through s.",
            "Immutable reborrow from L29. No writes through s while it lasts.",
        ],
        [
            "s holds a mutable reference here.",
            "s holds a mutable reference.",
        ],
        "DrawnSpan { from: OnEdge(bb3[3], bb4[0]), to: [Before(bb5[0])]",
    );
}

fn inline_push_end(fixture: &str, span: &str, end: &str, loan: &str) {
    check_bend(
        fixture,
        span,
        "revoked_privilege",
        "full_privilege#3",
        end,
        [
            &format!(
                "While the mutable borrow of s2 in m from {loan} lasts, you can’t use s2 directly."
            ),
            &format!("During s2’s mutable borrow from {loan}, you can’t use s2 directly."),
        ],
        ["s2 owns its String."; 2],
        "DrawnSpan { from: OnEdge(bb5[4], bb6[0]), to: [Before(bb7[0])]",
    );
}

#[test]
fn the_slope_after_push_is_past_the_inline_else_loan() {
    inline_push_end(
        "known_bugs/1720_inline_else_loans",
        "s2@L9-10",
        "s2@L10:dot:mutable_reacquire",
        "L5",
    );
}
#[test]
fn the_slope_after_push_is_past_the_issue_loan() {
    inline_push_end(
        "rv3_issues/1720_borrow_in_arm_else_one_line",
        "s2@L7-8",
        "s2@L8:dot:mutable_reacquire",
        "L3",
    );
}
