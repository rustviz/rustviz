//! The producer is deliberately absent. Records below use rustc's
//! LocalDefId, local and location numbers on the pinned nightly.
use super::*;
use serde_json::json;

fn record(body: u32, function: &str, l: u32, slot: &str, at: &str, bucket: &str) -> Value {
    let text = format!("This is the last use of this reference in {slot} on this path.");
    let mut c = json!({
        "body":body,"function":function,"id":format!("{body}:1"),"template":"last_use.path",
        "family":"Borrow","predicate":"Borrow(LastUse)","kind":"EventAtMark","subject":{"binding":l},
        "marks":["DotEffect(SiteId(1))"],"witness":format!("Point(At({at}))"),
        "view":"Runtime","window":"At","stated":{"force":"Universal","asserted":[]},
        "support":{"atoms":[{"obs":0,"guards":[]}],"yes":[],"no":[],"maybe":[],"unknown":[],"cutoffs":0,"invalid":0},
        "evidence":[{"at":format!("At({at})"),"obs":0,"local":l,"atoms":[0],"incoming":null}],
        "selected":[0],"audit":"supported","exhausted":false
    });
    c["support"][bucket] = json!([0]);
    json!({"version":1,"errors":[],"carriers":{"dot":1},"unbound":{},"records":[{
        "panel":"timeline","target":"test","part":null,"ordinal":0,"clause":0,"kind":"dot",
        "text":text,"range":[0,text.len()],"qualifier":"","qualifier_range":null,
        "slots":[{"text":slot,"range":null}],"claims":[c]
    }]})
}
fn restrict(v: &mut Value, qual: &str) {
    let r = &mut v["records"][0];
    r["qualifier"] = json!(qual);
    r["qualifier_range"] = json!([0, qual.len()]);
    r["range"] = json!([qual.len() + 2, qual.len() + 2 + r["text"].as_str().unwrap().len()]);
    r["claims"][0]["stated"] = json!({"force":"Conditional","asserted":[[[1,0]]]});
}
fn panel(v: &Value) -> String {
    let r = &v["records"][0];
    let q = r["qualifier"].as_str().unwrap().replace('"', "&quot;");
    let prefix = if q.is_empty() { String::new() } else { format!("{q}: ") };
    let text = r["text"].as_str().unwrap();
    let id = r["claims"][0]["id"].as_str().unwrap();
    format!(
        r#"<svg><circle data-rv-id="test" data-rv-kind="dot" data-rv-line="1" data-tooltip-text="{prefix}{text}" data-rv-claim="{id}"/></svg>"#
    )
}
fn run(src: &str, v: &Value, svg: &str) -> Result<Run, String> {
    check("pin", src, v, "<svg/>", svg)
}
fn expect(src: &str, v: &Value, counterexample: Option<&str>) {
    let result = run(src, v, &panel(v)).unwrap();
    let n = &result.counts["last_use.path"];
    assert_eq!(n.tested, 1, "skips {:?}", n.skips);
    assert_eq!(
        n.failed,
        usize::from(counterexample.is_some()),
        "{:?}",
        result.violations
    );
    if let Some(why) = counterexample {
        let witness = &result.violations[0].4;
        assert!(witness.contains(why), "{witness}");
        eprintln!("caught {witness}");
    }
}

pub fn counterexamples() {
    // The first argument of show still carries the loan through _4.
    let pending = include_str!("../../fixtures/text_claims/fam1_alias.rs");
    expect(pending, &record(4, "pending", 2, "s", "bb0[7]", "yes"), Some("bb1[6]"));
    // The producer may even claim full support. The NLL issue is
    // assigned back through r, whose next reborrow feeds push.
    let src = include_str!("../../../../rustviz-plugin/tests/self_assign_mut_ref_1556.rs");
    let mut v = record(6, "main", 2, "r", "bb1[7]", "yes");
    let r = &mut v["records"][0];
    let text = "The mutable borrow of *r ends.";
    r["text"] = json!(text);
    r["range"] = json!([0, text.len()]);
    let claim = &mut r["claims"][0];
    claim["template"] = json!("borrow.end");
    claim["predicate"] = json!("Borrow(End)");
    claim["subject"] = json!({"binding":2,"loan":1,"issue":"bb1[5]","origin":{"local":2}});
    claim["witness"] = json!("Edge(bb1[6], bb1[7])");
    claim["evidence"][0]["at"] = json!("Before(bb1[7])");
    claim["evidence"][0]["incoming"] = json!("bb1[6]");
    let res = run(src, &v, &panel(&v)).unwrap();
    assert_eq!(res.counts["borrow.end"].failed, 1);
    assert!(res.violations[0].4.contains("reborrow stored back within region"));
    let cases = [
        (
            "edition2024/progen_1906_2711_37_event_on_dead_column",
            4,
            "run",
            2,
            "m",
            "bb0[1]",
            "bb10[1]",
            "If flag is true",
        ),
        (
            "let_else_borrow_ends_in_else_1573",
            8,
            "in_an_arm",
            3,
            "s",
            "bb0[1]",
            "bb2[5]",
            "If c is false",
        ),
        (
            "rv3_issues/1695_mut_read_then_oneline_if",
            3,
            "run",
            3,
            "r",
            "bb1[6]",
            "bb5[2]",
            "On the If path",
        ),
    ];
    for (name, body, f, l, slot, at, later, qual) in cases {
        let src = std::fs::read_to_string(format!("../rustviz-plugin/tests/{name}.rs")).unwrap();
        let mut v = record(body, f, l, slot, at, "maybe");
        expect(&src, &v, Some(later));
        restrict(&mut v, qual);
        expect(&src, &v, None);
        if name.starts_with("rv3_issues/") {
            expect(&src, &record(body, f, l, slot, later, "yes"), None);
        }
    }
    // The named outer guard includes the nested alternative even
    // when that alternative tests the same argument with opposite
    // polarity. A later reborrow there refutes last use at bb0[1].
    let src = include_str!("../../../../rustviz-plugin/tests/edition2024/progen_1906_2711_37_event_on_dead_column.rs");
    for later in ["let r = &*m;", "let r = &mut *m;", "m.clear();", "m.push('!');", "len_of(m);"] {
        let changed = src.replace("len_of(r2);", later);
        let mut v = record(4, "run", 2, "m", "bb0[1]", "maybe");
        restrict(&mut v, "If flag is true");
        expect(&changed, &v, Some("counterexample"));
    }
    // A universal at the reborrow is false. On the failure arm the
    // format arguments borrow _2 again before panic_fmt, without Return.
    let src = include_str!("../../../../rustviz-plugin/tests/let_else_borrow_ends_in_else_1573.rs");
    expect(
        src,
        &record(9, "panics_in_else", 2, "s", "bb0[1]", "maybe"),
        Some("bb1[5]"),
    );
    expect(src, &record(10, "if_panics", 2, "s", "bb0[1]", "maybe"), Some("bb2[6]"));
    // C2205. At the borrow supplying look_ref, ry is already a direct
    // holder. No narrowing rescues y. The later use of ry itself is final.
    let src = include_str!("../../../../rustviz-plugin/tests/stored_borrow_sharers_974.rs");
    expect(src, &record(9, "main", 103, "y", "bb31[16]", "no"), Some("bb32[10]"));
    expect(src, &record(9, "main", 104, "ry", "bb32[10]", "yes"), None);
}

pub fn mutations() {
    let src = include_str!("../../../../rustviz-plugin/tests/rv3_issues/1695_mut_read_then_oneline_if.rs");
    let wide = record(3, "run", 3, "r", "bb1[6]", "maybe");
    let mut narrow = wide.clone();
    restrict(&mut narrow, "On the If path");
    expect(src, &narrow, None);
    expect(src, &wide, Some("bb5[2]"));
    let control = record(3, "run", 3, "r", "bb5[2]", "yes");
    let svg = panel(&control);
    expect(src, &control, None);
    let invalid = |v: &Value, svg: &str, reason: &str| {
        let Err(e) = run(src, v, svg) else {
            panic!("accepted {reason}")
        };
        assert!(e.contains(reason), "{e}");
        eprintln!("caught {e}");
    };
    let mut v = control.clone();
    v["records"][0]["claims"][0]["support"]["yes"] = json!([]);
    v["records"][0]["claims"][0]["support"]["no"] = json!([0]);
    expect(src, &v, Some("atom 0"));
    let mut v = control.clone();
    v["records"][0]["claims"][0]["evidence"][0]["atoms"] = json!([]);
    invalid(&v, &svg, "evidence");
    invalid(&control, &svg.replace("last use", "next use"), "visible text");
    let mut v = control.clone();
    v["records"][0]["claims"][0]["predicate"] = json!("Drop(ScopeEnd)");
    invalid(&v, &svg, "predicate");
    let mut v = control.clone();
    v["version"] = json!(2);
    invalid(&v, &svg, "version");
    let mut v = control.clone();
    v["records"] = json!([control["records"][0], control["records"][0]]);
    invalid(&v, &svg, "duplicate");
    invalid(&control, &svg.replace("3:1", "3:2"), "orphan");
    let mut v = control.clone();
    v["records"][0]["claims"][0]["stated"]["force"] = json!("Existential");
    expect(src, &v, Some("force mismatch"));
    let mut v = control.clone();
    v["records"][0]["text"] = json!("This is the next use of this reference in r on this path.");
    expect(src, &v, Some("unrecognized sentence"));
    let mut v = control;
    v["records"][0]["claims"][0]["witness"] = json!("Point(Before(bb5[2]))");
    invalid(&v, &svg, "evidence");
    if std::env::var_os("RV_INVARIANTS_ONLY").is_none() {
        let entry = ("demo", "owns", 1, ("example", 0, &[9usize][..]));
        let key = ("demo".to_owned(), "owns".to_owned(), 1, 9, 0);
        let names = ["demo".to_owned()];
        assert!(verify_list(&names, &mut vec![key.clone()], &[entry]).is_ok());
        assert!(verify_list(&names, &mut vec![], &[entry]).is_err());
        assert!(verify_list(&names, &mut vec![key.clone()], &[]).is_err());
        assert!(verify_list(&[], &mut vec![], &[entry]).is_err());
        assert!(verify_list(&names, &mut vec![key], &[entry, entry]).is_err());
    }
}

pub fn other_predicates() {
    let src = r#"fn transfer(input:String) { let target=input; drop(target); }
fn copy(input:u32) { let target=input; drop(target); }
fn owners(input:String) { let a=input; drop(a); }
fn staged(c:bool) { let a=if c {1} else {2}; drop(a); }
fn generation(mut input:&i32,other:&'static i32){let r=&*input; input=other; let s=&*input;}
fn staged_drop(c:bool,input:String) { let a=if c {let s=input;s} else {input}; drop(a); }
"#;
    // The reassignment at [5] separates the read at [1] from [8].
    expect(src, &record(7, "generation", 1, "input", "bb0[1]", "yes"), None);
    let bodies = holders::nll_bodies(src).unwrap();
    for (name, template, slot, l, at, stop, expected) in [
        ("transfer", "moved", "input", 1, "At(bb0[1])", "", true),
        ("copy", "moved", "input", 1, "At(bb0[1])", "", false),
        ("owners", "owns", "a", 2, "AfterNormal(bb0[1])", "Before(bb0[5])", true),
        ("owners", "owns", "a", 2, "AfterNormal(bb0[1])", "Before(bb0[6])", false),
        ("owners", "scope_end", "a", 2, "At(bb2[0])", "", true),
        // drop(_2) is a drop obligation, not the end of the binding.
        ("owners", "scope_end", "a", 2, "At(bb1[3])", "", false),
        (
            "staged",
            "init.staged",
            "a",
            2,
            "AfterNormal(bb1[0])",
            "Before(bb3[1])",
            true,
        ),
        (
            "staged",
            "init.staged",
            "a",
            2,
            "AfterNormal(bb3[1])",
            "Before(bb3[4])",
            false,
        ),
        // NLL bb1[3] moves _5 into _3. Its pending Drop can interrupt
        // the path, but only the normal edge reaches the joining ForLet.
        (
            "staged_drop",
            "init.staged",
            "a",
            3,
            "AfterNormal(bb1[3])",
            "Before(bb1[4])",
            true,
        ),
        // Even with possible later unwinds, a normal return missing
        // the completion (here the observation starts too late) fails.
        (
            "staged_drop",
            "init.staged",
            "a",
            3,
            "AfterNormal(bb4[1])",
            "Before(bb4[4])",
            false,
        ),
    ] {
        let b = bodies.iter().find(|b| b.mir.function == name).unwrap();
        let (text, family, predicate, kind, mark) = match template {
            "moved" => (
                "Move from input",
                "Transfer",
                "Transfer(Moved(TransferId(0)))",
                "arrow",
                "Arrow(ArrowId(0))",
            ),
            "scope_end" => (
                "a goes out of scope",
                "Drop",
                "Drop(ScopeEnd)",
                "dot",
                "DotEffect(SiteId(1))",
            ),
            "owns" => (
                "a is the owner of the resource",
                "State",
                "State(Owns)",
                "line",
                "Stroke { lane: LaneId(0), from: SiteId(0), to: SiteId(1) }",
            ),
            _ => (
                "After the branches join, a holds this value",
                "Staging",
                "Staging(Init { staged: true })",
                "line",
                "Stroke { lane: LaneId(0), from: SiteId(0), to: SiteId(1) }",
            ),
        };
        let mut v = record(b.mir.id.unwrap(), name, l, slot, "bb0[0]", "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(text);
        r["kind"] = json!(kind);
        let c = &mut r["claims"][0];
        c["kind"] = json!(if template == "owns" { "State" } else { "EventAtMark" });
        c["family"] = json!(family);
        c["predicate"] = json!(predicate);
        c["marks"] = json!([mark]);
        c["template"] = json!(template);
        c["evidence"][0]["at"] = json!(at);
        c["witness"] = json!(if stop.is_empty() {
            format!("Point({at})")
        } else {
            format!("DrawnSpan {{ from: {at}, to: [{stop}], avoid: [], arms: [] }}")
        });
        if !stop.is_empty() {
            c["window"] = json!("Throughout");
        }
        if template == "init.staged" {
            c["completion"] = json!(if name == "staged_drop" { "bb4[1]" } else { "bb3[1]" });
        }
        let r = surface::Record::deserialize(&*r).unwrap();
        let c = &r.claims[0];
        let obs = witness::parse(&c.witness).unwrap();
        c.validate(&obs, kind).unwrap();
        let verdict = paths::judge(&paths::Graph::new(b, std::slice::from_ref(b)), c, &obs, &r, slot);
        eprintln!("{name} {template} {at} to {stop}: {verdict:?}");
        assert!(matches!(
            (expected, verdict),
            (true, Verdict::Pass(_)) | (false, Verdict::Fail(_))
        ));
    }
}

pub fn implicit_exits() {
    // The successful checked paths loop. Only the failure exit can
    // witness _11 = &_3 at bb1[5] on a finished path.
    let src = include_str!("../../fixtures/text_claims/implicit.rs");
    for (body, function) in [
        (3, "bound"),
        (4, "overflow"),
        (5, "divide"),
        (7, "uninhabited"),
        (8, "no_return"),
    ] {
        expect(src, &record(body, function, 3, "s", "bb0[1]", "maybe"), Some("bb1[5]"));
    }
    // In rows, 0 < 1 at bb0[21] and bb1[11]. The zero in the
    // diagnostic payload is the index, not the assertion condition.
    let src = include_str!("../../../../rustviz-plugin/tests/aggregate_operand_loans_1657.rs");
    expect(src, &record(23, "rows", 5, "r", "bb2[7]", "yes"), None);
}

pub fn unwind_exits() {
    // A universal at the reborrow must be refuted by the shared
    // borrow in bb1, even though the subsequent calls have targets.
    for (src, function, local) in [
        (include_str!("../../fixtures/text_claims/scan_vec.rs"), "scan_vec", 2),
        (include_str!("../../fixtures/text_claims/index_vec.rs"), "index_vec", 3),
        (
            include_str!("../../fixtures/text_claims/unwrap_none.rs"),
            "unwrap_none",
            3,
        ),
        (
            include_str!("../../fixtures/text_claims/closure_assert.rs"),
            "closure_assert",
            3,
        ),
    ] {
        expect(src, &record(3, function, local, "s", "bb0[1]", "maybe"), Some("bb1[5]"));
    }
}

pub fn drop_exits() {
    // _3 = &mut (*_2) is followed by copy (*_2) before the Drop on c.
    for (src, read, drop_at, replace) in [
        (
            include_str!("../../fixtures/text_claims/drop_scope.rs"),
            "bb1[3]",
            (1, 8),
            false,
        ),
        (
            include_str!("../../fixtures/text_claims/drop_temporary.rs"),
            "bb1[2]",
            (1, 5),
            false,
        ),
        (
            include_str!("../../fixtures/text_claims/drop_destructure.rs"),
            "bb1[4]",
            (2, 6),
            false,
        ),
        (
            include_str!("../../fixtures/text_claims/drop_reassign.rs"),
            "bb1[2]",
            (1, 8),
            true,
        ),
    ] {
        expect(src, &record(3, "probe", 2, "s", "bb0[1]", "maybe"), Some(read));
        // A later FalseUnwind could also witness the read. Pin the
        // actual Drop independently, including the replacement bit.
        let bodies = holders::nll_bodies(src).unwrap();
        let probe = bodies.iter().find(|b| b.mir.function == "probe").unwrap();
        let drop = &probe.mir.steps[&drop_at];
        assert!(drop.may_unwind);
        assert_eq!(drop.flag == "replace", replace);
    }
}

// The synthetic producer reports support in each case. The independent
// checks must instead follow the MIR in the existing source fixtures.
fn loan_record(
    body: u32,
    function: &str,
    binding: u32,
    slot: &str,
    loan: u32,
    base: u32,
    issue: &str,
    edge: Option<(&str, &str)>,
    template: &str,
    pred: &str,
    text: &str,
) -> Value {
    let mut v = record(body, function, binding, slot, issue, "yes");
    let r = &mut v["records"][0];
    r["text"] = json!(text);
    r["range"] = json!([0, text.len()]);
    let c = &mut r["claims"][0];
    c["template"] = json!(template);
    c["predicate"] = json!(format!("Borrow({pred})"));
    c["subject"] = json!({"binding":binding,"loan":loan,"issue":issue,"origin":{"local":base}});
    if let Some((p, q)) = edge {
        c["witness"] = json!(format!("Edge({p}, {q})"));
        c["evidence"][0]["at"] = json!(format!("Before({q})"));
        c["evidence"][0]["incoming"] = json!(p);
    }
    v
}

#[test]
fn fam1b_callee_can_retarget() {
    // _19 = &mut _7, then IndexMut and put. In put, (*_2) = move _4
    // stores v through right. A local reaching assignment cannot certify it.
    let src = include_str!("../../../../rustviz-plugin/tests/rv3_issues/1756_setter_two_destinations.rs");
    for (k, at) in [(0, "bb3[1]"), (1, "bb6[1]")] {
        let v = loan_record(
            5,
            "main",
            7,
            "right",
            k,
            1,
            at,
            Some(("bb21[4]", "bb22[0]")),
            "borrow.stops",
            "Stops",
            "The borrow ended here; its holder right doesn't use it again on this path.",
        );
        let result = run(src, &v, &panel(&v)).unwrap();
        let count = &result.counts["borrow.stops"];
        assert_eq!(count.skips.get("possible callee retarget through &mut"), Some(&1));
    }
}

#[test]
fn fam1b_conditional_capture() {
    // bb6 has a normal route through bb10 bypassing _11 = &mut _1
    // and _10 = {closure ...} in bb8. Static semantics must NOT decide from
    // `let o = Some(1)` that the None bypass cannot run: an unqualified
    // universal claim must not pass (matching the parameter case below).
    let src = include_str!("../../../../rustviz-plugin/tests/closure_in_one_line_arm_1420.rs");
    let v = loan_record(
        7,
        "mutable_capture",
        1,
        "v",
        1,
        1,
        "bb8[4]",
        None,
        "borrow.origin",
        "Origin",
        "v's resource is mutably borrowed by c; v can't be used while the borrow is live.",
    );
    let result = run(src, &v, &panel(&v)).unwrap();
    let count = &result.counts["borrow.origin"];
    assert_eq!((count.tested, count.failed), (0, 0), "{:?}", count.skips);

    // Retain the bypass check with an actual Option argument. None
    // takes bb0 -> bb4 and skips _6 = &mut _2 at bb2[4].
    let src = "pub fn capture(o: Option<i32>) {
        let mut v = 0;
        if let Some(_x) = o { let mut c = || v += 1; c(); }
    }";
    let v = loan_record(
        3,
        "capture",
        2,
        "v",
        0,
        2,
        "bb2[4]",
        None,
        "borrow.origin",
        "Origin",
        "v's value is mutably borrowed by c; v can't be used while the borrow is live.",
    );
    let result = run(src, &v, &panel(&v)).unwrap();
    assert!(result
        .violations
        .iter()
        .any(|e| e.4.contains("capture bypassed on normal branch")));
}

#[test]
fn fam1b_call_return() {
    // bb4[4] borrows w into _15, consumed at bb4[5]. On its normal
    // return to bb5 this borrow is over. At the call it is still live.
    let src = include_str!("../../../../rustviz-plugin/tests/boxed_closure_drop_1107.rs");
    for text in [
        "w's resource is no longer mutably borrowed.",
        "This borrow ends when push returns.",
    ] {
        let v = loan_record(
            10,
            "through_ref_dropped",
            1,
            "w",
            2,
            1,
            "bb4[4]",
            Some(("bb4[5]", "bb5[0]")),
            "borrow.end",
            "End",
            text,
        );
        let result = run(src, &v, &panel(&v)).unwrap();
        let count = &result.counts["borrow.end"];
        assert_eq!((count.tested, count.failed), (1, 0));
    }
    let early = loan_record(
        10,
        "through_ref_dropped",
        1,
        "w",
        2,
        1,
        "bb4[4]",
        Some(("bb4[4]", "bb4[5]")),
        "borrow.end",
        "End",
        "w's resource is no longer mutably borrowed.",
    );
    assert_eq!(run(src, &early, &panel(&early)).unwrap().counts["borrow.end"].failed, 1);
}

#[test]
fn fam1m_guarded_release() {
    // _12 = &mut _2 at bb3[7] issues bw1 in '?4. It includes
    // bb3[8] and bb5[6]. Only None reaches bb8, bypassing bb3.
    let src = include_str!("../../../../rustviz-plugin/tests/rv3_issues/1750_if_arms_mixed_kinds.rs");
    for text in [
        "On paths where this mutable borrow was made, it ends here; that loan no longer restricts access.",
        "On paths where this mutable borrow of b was made, it ends here.",
        "The mutable borrow of b ends here on the paths where it was made, so that loan no longer restricts access.",
    ] {
        for (from, to, failed) in [("bb5[6]", "bb8[0]", 1), ("bb3[7]", "bb3[8]", 1)] {
            let v = loan_record(
                3,
                "main",
                6,
                "h",
                1,
                2,
                "bb3[7]",
                Some((from, to)),
                "borrow.end",
                "End",
                text,
            );
            let result = run(src, &v, &panel(&v)).unwrap();
            let n = &result.counts["borrow.end"];
            if from == "bb5[6]" {
                assert_eq!(n.skips.get("unproved loan across payload test"), Some(&1));
            } else {
                assert_eq!((n.tested, n.failed), (1, failed), "{text} {:?}", n.skips);
            }
        }
    }
}

#[test]
fn fam1m_holder_guard() {
    // bb6[3] assigns _7 = &mut _1. The receiver _9 = &mut (*_7)
    // is reserved at bb6[7], before bb6[13] retargets _7. push
    // consumes _9 at bb7[1]. '?2 ends on return to bb8.
    let src = include_str!("../../../../rustviz-plugin/tests/nrfix2_twophase_repoint.rs");
    for text in [
        "On the paths that gave q a mutable borrow of a, that borrow ends here.",
        "On paths where q holds this mutable borrow of a, it ends here.",
        "q's mutable borrow ends; this is the borrow of a.",
    ] {
        let v = loan_record(
            7,
            "main",
            7,
            "q",
            0,
            1,
            "bb6[3]",
            Some(("bb7[1]", "bb8[0]")),
            "borrow.end",
            "End",
            text,
        );
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts["borrow.end"];
        assert_eq!((n.tested, n.failed), (1, 0), "{text} {:?}", n.skips);
    }
}

#[test]
fn fam1m_constant_projection() {
    // Either projected alternative can supply x. Neither loan
    // proves the named origin on every successful pattern path.
    let src = include_str!("../../../../rustviz-plugin/tests/or_pattern_let_else_ref_different_places.rs");
    for (loan, issue, field) in [(5, "bb12[1]", 0), (0, "bb11[1]", 1)] {
        let text = format!(
            "t.{field}'s resource is immutably borrowed by x; t.{field} is read-only while the borrow is live."
        );
        let mut v = loan_record(
            3,
            "main",
            1,
            "t",
            loan,
            1,
            issue,
            None,
            "borrow.origin",
            "Origin",
            &text,
        );
        restrict(&mut v, "If the pattern matches");
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts["borrow.origin"];
        assert_eq!(n.skips.get("unresolved projected discriminant"), Some(&1), "{field} {} {:?}", n.tested, n.skips);
    }
}

#[test]
fn fam1c_reborrow_store() {
    // Either _67 = &mut (*_63) or _67 = &mut (*_71) reaches
    // _66 = &mut (*_67); _63 = move _66. Only the former is self.
    let src = include_str!("../../../../rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs");
    for (arm, failed) in [("", 1), ("On the Else path", 0)] {
        let mut v = loan_record(
            3,
            "main",
            63,
            "m",
            23,
            63,
            "bb36[1]",
            Some(("bb37[2]", "bb37[3]")),
            "borrow.end",
            "End",
            "m now holds the reborrow through its previous reference.",
        );
        if !arm.is_empty() {
            restrict(&mut v, arm);
        }
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts["borrow.end"];
        assert_eq!((n.tested, n.failed), (1, failed), "{arm} {:?}", n.skips);
    }
}

#[test]
fn fam1c_surviving_reference() {
    // The write through _1 kills bw0. AddWithOverflow reads (*_3).
    let src = include_str!("../../../../rustviz-plugin/tests/rv3_write_targets.rs");
    for (text,failed) in [("kept's mutable borrow ends; this is the borrow of the data behind slot.",1),
        ("Giving *slot another reference ends the borrow checker's loan of the data behind *slot, but kept still holds its reference and uses it later: what *slot pointed to stays borrowed through kept.",0)] {
        let v=loan_record(13,"nested_slot_repoint",3,"kept",0,1,"bb0[1]",Some(("bb0[5]","bb0[6]")),"borrow.end","End",text);
        let result=run(src,&v,&panel(&v)).unwrap();
        let n=&result.counts["borrow.end"];
        assert_eq!((n.tested,n.failed),(1,failed),"{text} {:?}",n.skips);
    }
}

#[test]
fn fam1c_empty_first_visit() {
    let src = include_str!("../../../../rustviz-plugin/tests/rv3_facts_review_1854.rs");
    // _2 .. _7 all start at None. bb7 reads them before &_1.
    for (h, i) in [(2, 17), (3, 13), (4, 9), (5, 5), (6, 1), (7, 0)] {
        let before = if i == 0 {
            "bb4[3]".to_owned()
        } else {
            format!("bb7[{i}]")
        };
        let after = if i == 0 {
            "bb7[0]".to_owned()
        } else {
            format!("bb7[{}]", i + 1)
        };
        let mut v=loan_record(26,"chain",h,&format!("o{}",h-1),3,1,"bb7[22]",Some((&before,&after)),
            "borrow.continues","Continues","A reference here is no longer used, but the borrow checker still tracks the borrow: the data behind r0 stays borrowed.");
        v["records"][0]["claims"][0]["kind"] = json!("State");
        v["records"][0]["claims"][0]["subject"]["origin"] = Value::Null;
        if i == 0 {
            restrict(&mut v, "On the path that runs the loop's body");
        }
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts["borrow.continues"];
        assert_eq!((n.tested, n.failed), (1, 1), "{h} {:?}", n.skips);
    }
}

#[test]
fn fam1c_iterator_receiver() {
    let src = include_str!("../../../../rustviz-plugin/tests/if_exit_borrow_end.rs");
    // Two different into_iter moves initialize _9 and _38. Each is
    // borrowed at its own next call, including the final iteration.
    for (k, issue) in [(0, "bb7[5]"), (6, "bb23[4]")] {
        let mut v = loan_record(3, "main", 1, "v", k, 1, issue, None, "borrow.continues", "Continues",
            "The for loop's iterator keeps this borrow live until the loop ends, or, on a path that leaves through a break, until the iterator's last use.");
        v["records"][0]["claims"][0]["kind"] = json!("State");
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts["borrow.continues"];
        assert_eq!((n.tested, n.failed), (1, 0), "{k} {:?}", n.skips);
    }
}

#[test]
fn fam2_operand_checks_ignore_producer_support() {
    // Fabricate a "yes" even in the negative cases. No plugin facts
    // or plugin verdicts enter the independently compiled MIR.
    let probe = |src: &str, body, function, local, slot, at, template: &str, pred: &str, flow: Value, text: &str, failed| {
        let mut v = record(body, function, local, slot, at, "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(text);
        r["range"] = json!([0,text.len()]);
        let c = &mut r["claims"][0];
        c["family"] = json!("Transfer");
        c["template"] = json!(template);
        c["predicate"] = json!(format!("Transfer({pred})"));
        c["subject"]["flow"] = flow;
        c["marks"] = json!([format!("Operand({at})")]);
        let result = run(src, &v, &panel(&v)).unwrap();
        let counts = &result.counts[template];
        assert_eq!(counts.tested, 1, "{:?}", counts.skips);
        assert_eq!(counts.failed, failed, "{:?}", result.violations);
    };
    // bb0[7] installs a in _4.1 and b in _4.2. bb4[3] reads
    // _4.2 into x, bb5[1] reads _4.1 into the very same binding.
    for (at, failed) in [("bb4[3]", 1), ("bb5[1]", 0)] {
        probe(
            include_str!("../../../../rustviz-plugin/tests/or_pattern_join_review.rs"),
            5, "temporary", 2, "a", at, "flow.moved",
            "Moved { from: _2, to: Some(8), part: false, callee: None }",
            json!({"Moved":{"from":{"local":2,"projection":[]},"to":8,"part":false,"callee":null}}),
            "Move from a to the value being prepared for x.", failed,
        );
    }
    // Saying "one alternative" requires evidence for both outcomes.
    // bb5[1] on its own only witnesses the move to x.
    probe(
        include_str!("../../../../rustviz-plugin/tests/or_pattern_join_review.rs"),
        5, "temporary", 2, "a", "bb5[1]", "flow.moved",
        "Moved { from: _2, to: Some(8), part: false, callee: None }",
        json!({"Moved":{"from":{"local":2,"projection":[]},"to":8,"part":false,"callee":null}}),
        "Move from a to the value being prepared for x on one pattern alternative.", 1,
    );
    // bb5[1] returns &mut i32. bb6[0] initializes xw with &mut (*_5).
    for (kind, mutable, failed) in [("mutable", true, 0), ("shared", false, 1)] {
        probe(
            include_str!("../../../../rustviz-plugin/tests/borrow_through_chain_1266.rs"),
            3, "main", 4, "xw", "bb6[0]", "flow.derived",
            &format!("Derived {{ producer: Some([5, 1]), to: 4, relation: Reborrow({mutable}) }}"),
            json!({"Derived":{"producer":[5,1],"to":4,"relation":{"Reborrow":mutable}}}),
            &format!("xw receives a {kind} reborrow through the reference returned by unwrap"), failed,
        );
    }
    // bb1[9] closes over &mut count. The function receives the
    // closure by value, the upvar itself has mutable reference type.
    for (kind, mutable, failed) in [("mutable", true, 0), ("shared", false, 1)] {
        probe(
            include_str!("../../../../rustviz-plugin/tests/closure_arg_ref_captures.rs"),
            9, "main", 5, "count", "bb1[9]", "flow.capture",
            &format!("Captured {{ by: [1, 9], mutable: {mutable}, call: Some([1, 11]) }}"),
            json!({"Captured":{"by":[1,9],"mutable":mutable,"call":[1,11]}}),
            &format!("The closure passed to run captures count by {kind} reference"), failed,
        );
    }
}

#[test]
fn fam1d_rejects_misleading_releases() {
    let mut missed = Vec::new();
    // Each fixture has a real loan and a region boundary. Neither
    // suffices to justify the particular text or incoming edge.
    let mut reject = |src: &str, mut v: Value, qualifier: &str| {
        if !qualifier.is_empty() {
            restrict(&mut v, qualifier);
        }
        let c = &v["records"][0];
        let result = run(src, &v, &panel(&v)).unwrap();
        let n = &result.counts[c["claims"][0]["template"].as_str().unwrap()];
        if n.failed != 1 {
            missed.push(format!("{} {:?}", c["text"], n.skips));
        }
    };
    // _14 = &mut _2 on the replacement path, before read.
    reject(
        include_str!("../../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs"),
        loan_record(
            14,
            "alternatives",
            19,
            "copy",
            0,
            2,
            "bb3[2]",
            Some(("bb9[4]", "bb9[5]")),
            "borrow.end",
            "End",
            "The shared borrow of a ends here; that loan no longer restricts access.",
        ),
        "",
    );
    // Both _7 and _13 borrow _2 at different source sites.
    reject(
        include_str!("../../../../rustviz-plugin/tests/field_repoint_call_alternatives.rs"),
        loan_record(
            8,
            "run",
            5,
            "h",
            0,
            2,
            "bb0[3]",
            Some(("bb10[4]", "bb11[0]")),
            "borrow.end",
            "End",
            "The shared borrow of a ends here; that loan no longer restricts access.",
        ),
        "",
    );
    // The first test of _4 must be true to issue the loan.
    reject(
        include_str!("../../../../rustviz-plugin/tests/destructure_cond_struct_1471.rs"),
        loan_record(
            9,
            "struct_pattern",
            13,
            "r",
            1,
            2,
            "bb5[2]",
            Some(("bb7[8]", "bb10[0]")),
            "borrow.end",
            "End",
            "On paths where this mutable borrow of m1 was made, it ends here; that loan no longer restricts access.",
        ),
        "If c is false",
    );
    // A retest might reach this edge with a previous iteration's loan.
    // No first-visit or carried-visit proof here. Do not credit the end.
    let mut v = loan_record(3,"main",2,"b",5,2,"bb14[3]",Some(("bb13[10]","bb14[0]")),"borrow.end","End",
        "This shared borrow of b ends here on the paths where it was made, so that loan no longer restricts access.");
    restrict(&mut v, "On the If path");
    let result = run(include_str!("../../../../rustviz-plugin/tests/shapes/cr_o18_loop_later.rs"), &v, &panel(&v)).unwrap();
    assert_eq!(result.counts["borrow.end"].skips.get("unproved previous iteration"), Some(&1));
    // _4 is reassigned and inspected after this dereference.
    reject(
        include_str!("../../../../rustviz-plugin/tests/repoint_review.rs"),
        loan_record(
            16,
            "indirect",
            4,
            "r",
            0,
            1,
            "bb0[10]",
            Some(("bb0[36]", "bb0[37]")),
            "borrow.last_holder",
            "LastHolderUse",
            "The borrow checker tracks this borrow until r's last use here.",
        ),
        "",
    );
    // The first successful test selects field zero.
    reject(
        include_str!("../../../../rustviz-plugin/tests/or_pattern_let_else_ref_different_places.rs"),
        loan_record(
            3,
            "main",
            1,
            "t",
            5,
            1,
            "bb12[1]",
            None,
            "borrow.origin",
            "Origin",
            "t.0's resource is immutably borrowed by x in this alternative; t.0 is read-only while the borrow is live.",
        ),
        "If the pattern matches",
    );
    assert!(missed.is_empty(), "{missed:#?}");
}

#[test]
fn fam1d_guarded_last_use() {
    // _8 compares the reborrow of _3 with "a". Only its true edge
    // tests _2, and that guard must also succeed to enter bb6.
    let src = include_str!("../../../../rustviz-plugin/tests/p4_arm_review.rs");
    let mut v = loan_record(
        7,
        "compared",
        3,
        "r",
        0,
        1,
        "bb0[2]",
        Some(("bb6[2]", "bb6[3]")),
        "borrow.last_holder",
        "LastHolderUse",
        "The borrow ended after r's last use at L15 on this path.",
    );
    restrict(&mut v, "On the \"a\" if c path");
    let result = run(src, &v, &panel(&v)).unwrap();
    let count = &result.counts["borrow.last_holder"];
    assert_eq!((count.tested, count.failed), (1, 0), "{:?}", count.skips);
}

#[test]
fn fam1d_replacement_generation() {
    // _16 = &_1 is used to build the replacement Shelf. bb12 drops the
    // old _3, bb13 moves in _10, and bb15 reads from the new _3.0.
    let src = include_str!("../../../../rustviz-plugin/tests/holder_borrows_1094.rs");
    let mut v = loan_record(
        11, "overwritten", 1, "g", 1, 1, "bb8[3]", Some(("bb18[4]", "bb19[0]")),
        "borrow.end", "End",
        "g's resource is no longer immutably borrowed. The borrow checker tracks this borrow until the last use of the replacement value in s2 here.",
    );
    let result = run(src, &v, &panel(&v)).unwrap();
    let count = &result.counts["borrow.end"];
    assert_eq!((count.tested, count.failed), (1, 0), "{:?}", count.skips);
    // The same true end cannot justify an explanation naming h.
    let record = &mut v["records"][0];
    let wrong = record["text"].as_str().unwrap().replace("in s2 here", "in h here");
    record["range"] = json!([0, wrong.len()]);
    record["text"] = json!(wrong);
    let result = run(src, &v, &panel(&v)).unwrap();
    assert_eq!(result.counts["borrow.end"].skips.get("unproven replacement use"), Some(&1));
}

#[test]
fn selected_field_is_not_a_sibling_read() {
    let src = include_str!("../../../../rustviz-plugin/tests/aggregate_hold_end_1941.rs");
    // copy = pair; only pair.0 may have been changed. Both projections
    // at the end read field 1, whose reference is &_4 (c).
    for (body, name, local, read, next) in [
        (14, "alternatives", 19, "bb9[4]", "bb9[5]"),
        (15, "overwritten_field", 13, "bb7[4]", "bb7[5]"),
    ] {
        for (loan, base, issue) in [(0, 2, "bb3[2]"), (1, 3, "bb3[5]")] {
            let v = loan_record(body, name, local, "copy", loan, base, issue, Some((read, next)),
                "borrow.last_holder", "LastHolderUse", "copy uses this borrow for the last time here.");
            let result = run(src, &v, &panel(&v)).unwrap();
            let count = &result.counts["borrow.last_holder"];
            eprintln!("{name} {issue}: tested {}, failed {}, skipped {:?} {:?}", count.tested, count.failed, count.skips, result.violations);
            assert_eq!((count.tested, count.failed), (1, 1));
        }
    }
}

#[test]
fn runtime_attributions_need_more_than_region_liveness() {
    // Replay claims from the old panels independently of the renderer.
    let cases = [
        (include_str!("../../../../rustviz-plugin/tests/proof_argument_alias.rs"),
            loan_record(8, "main", 4, "h", 1, 1, "bb3[11]", Some(("bb6[4]", "bb7[0]")),
                "borrow.last_holder", "LastHolderUse", "h uses this borrow for the last time here.")),
        (include_str!("../../../../rustviz-plugin/tests/proof_slot_alias.rs"),
            loan_record(5, "main", 5, "first", 0, 1, "bb0[7]", Some(("bb2[0]", "bb4[0]")),
                "borrow.last_holder", "LastHolderUse", "first still points to a.")),
        (include_str!("../../../../rustviz-plugin/tests/proof_loop_exit.rs"),
            loan_record(6, "looped", 2, "a", 0, 2, "bb2[4]", Some(("bb4[7]", "bb5[0]")),
                "borrow.end", "End", "At loop exit the borrow checker still allows for zero iterations, when a would still be borrowed.")),
        (include_str!("../../../../rustviz-plugin/tests/proof_reborrow_issues.rs"), {
            let mut v = loan_record(9, "main", 3, "d8.a", 5, 2, "bb2[6]", Some(("bb6[4]", "bb7[0]")),
                "borrow.last_holder", "LastHolderUse", "d8.a uses this borrow for the last time here.");
            v["records"][0]["claims"][0]["subject"]["origin"] = Value::Null;
            v
        }),
    ];
    for (src, v) in cases {
        let result = run(src, &v, &panel(&v)).unwrap();
        eprintln!("{}: {:?}", v["records"][0]["text"], result.violations);
        assert_eq!(result.violations.len(), 1);
    }
}

#[test]
fn unused_reference_requires_the_actual_store_and_region_cut() {
    // _9 = &_2, _8 = &(*_9), _5 = move _8. It is the last
    // assignment, not the initial borrow, that installs c here.
    let src = include_str!("../../../../rustviz-plugin/tests/basic_if12.rs");
    for (holder, from, to, expected) in [
        ("c", "bb1[4]", "bb1[5]", 1),
        ("c", "bb1[2]", "bb1[3]", 0),
        ("x", "bb1[4]", "bb1[5]", 0),
    ] {
        let v = loan_record(3, "main", 2, "y", 1, 2, "bb1[2]", Some((from, to)), "borrow.end", "End",
            &format!("{holder} isn't used while it holds this borrow, so the borrow ends right away."));
        let result = run(src, &v, &panel(&v)).unwrap();
        let count = &result.counts["borrow.end"];
        assert_eq!((count.tested, count.failed), (expected, 0));
    }
}

#[test]
fn alias_d_redirect_does_not_use_sibling_loan() {
    // Recheck the old panel even when the renderer stops emitting it.
    // _6 = &_3 (second = &init). _5 gets &_1 then the reborrow of &_2.
    let src = include_str!("../../../../rustviz-plugin/tests/alias_d_redirect.rs");
    let mut v = loan_record(5, "main", 5, "first", 3, 3, "bb0[16]", Some(("bb2[0]", "bb4[0]")),
        "borrow.last_holder", "LastHolderUse", "first uses this borrow for the last time here.");
    restrict(&mut v, "On the path inside this macro invocation that panics");
    let result = run(src, &v, &panel(&v)).unwrap();
    let count = &result.counts["borrow.last_holder"];
    assert_eq!(count.skips.get("reference identity unproven"), Some(&1), "tested {}, skipped {:?}", count.tested, count.skips);
}

#[test]
fn alias_d_loan_after_snapshot() {
    // The second &_1 is issued in bb4, after the call returning _3.
    // The store through &mut x cannot supply either field of _3.
    let src = include_str!("../../../../rustviz-plugin/tests/alias_d_later.rs");
    let v = loan_record(9, "main", 3, "d8", 1, 1, "bb4[9]", Some(("bb6[4]", "bb7[0]")),
        "borrow.last_holder", "LastHolderUse", "d8 uses this borrow for the last time here.");
    let result = run(src, &v, &panel(&v)).unwrap();
    let count = &result.counts["borrow.last_holder"];
    assert_eq!(count.skips.get("reference identity unproven"), Some(&1), "tested {}, skipped {:?}", count.tested, count.skips);
}

// Forged, producer-supported point claims. Use the independent driver's
// actual locals and issues. Only the assertion and its truth are supplied.
#[test]
fn cov2_borrow_controls() {
    let src = r#"
pub fn forward(x: &i32) -> &i32 { &*x }
pub fn unrelated(x: &i32) -> &i32 { let _r = &*x; &8 }
pub fn static_result(x: &'static i32) -> &'static i32 { x }
pub fn aliased<'a>(mut x: &'a i32, y: &'a i32) -> &'a i32 {
    let mut change = || x = y;
    change();
    x
}
pub fn looping<'a>(mut x: &'a i32, mut n: u32) -> &'a i32 {
    while n > 0 { x = &9; n -= 1; }
    x
}
pub fn write(x: &mut i32) { *x += 1; }
pub fn own(x: i32) { let r = &x; std::hint::black_box(r); }
pub fn pair(x: (i32,i32)) { let r = &x.0; std::hint::black_box(r); }
pub fn formatting(x: i32, y: i32) { println!("{x} {y}"); }
pub fn staged(x: (String,i32)) { let a = &x; let b = &a.0; std::hint::black_box(b); }
pub fn reserve(mut x: Vec<usize>) { x.push(x.len()); }
"#;
    let bodies = holders::nll_bodies(src).unwrap();
    let body = |name: &str| bodies.iter().find(|b| b.mir.function == name).unwrap();
    let probe = |name: &str, at: Loc, l, slot, pred: &str, words: &str, loan: Option<u32>, yes| {
        let b = body(name);
        let where_ = format!("bb{}[{}]", at.0, at.1);
        let tpl = format!("borrow.{}", pred.to_ascii_lowercase());
        let mut v = record(b.mir.id.unwrap(), name, l, slot, &where_, "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(words);
        r["range"] = json!([0, words.len()]);
        let c = &mut r["claims"][0];
        c["marks"] = json!([format!("Operand({where_})")]);
        c["template"] = json!(tpl);
        c["predicate"] = json!(format!("Borrow({pred})"));
        c["subject"] = json!({"binding":l,"loan":loan,"issue":loan.map(|_| &where_)});
        let result = run(src, &v, &panel(&v)).unwrap();
        let count = &result.counts[&tpl];
        let pass = count.tested > count.failed;
        eprintln!(
            "{name} {where_} {} | {words} => {pass} {:?}",
            b.mir.steps[&at].stmt, count.skips
        );
        assert_eq!(pass, yes, "{name} {words}");
    };
    for name in [
        "forward",
        "unrelated",
        "static_result",
        "aliased",
        "looping",
    ] {
        let b = body(name);
        let (&at, _) = b
            .mir
            .steps
            .iter()
            .find(|(_, s)| {
                s.inputs.iter().any(|i| i.local == 1)
                    && (matches!(name, "forward" | "unrelated")
                        || s.dest.as_ref().is_some_and(|d| d.0 == 0))
            })
            .unwrap();
        probe(
            name,
            at,
            1,
            "x",
            "Caller",
            "The value x points to is immutably borrowed by the caller.",
            None,
            name == "forward",
        );
    }
    for (name, local, slot, yes) in [
        ("forward", 1, "x", true),
        ("write", 1, "x", false),
        ("own", 1, "x", false),
        ("own", 2, "r", false),
    ] {
        probe(
            name,
            (0, 0),
            local,
            slot,
            "Parameter",
            &format!("{slot} is an immutable borrow from the caller"),
            None,
            yes,
        );
    }
    for (name, ty, yes) in [
        ("forward", "&i32", true),
        ("forward", "&mut i32", false),
        ("write", "&i32", false),
        ("own", "&i32", false),
    ] {
        let b = body(name);
        let words = format!("The type of x is {ty}");
        let mut v = record(b.mir.id.unwrap(), name, 1, "x", "bb0[0]", "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(words);
        r["range"] = json!([0, words.len()]);
        let c = &mut r["claims"][0];
        c["marks"] = json!(["Operand(bb0[0])"]);
        c["template"] = json!("borrow.type");
        c["predicate"] = json!("Borrow(Type)");
        // The surface reader decodes XML before checking the slot.
        let result = run(src, &v, &panel(&v).replace('&', "&amp;")).unwrap();
        let count = &result.counts["borrow.type"];
        eprintln!("{name} {words} => {:?}", count.tested > count.failed);
        assert_eq!(count.tested > count.failed, yes);
    }
    let b = body("own");
    let (&k, loan) = b.borrows.first_key_value().unwrap();
    probe(
        "own",
        loan.at,
        2,
        "r",
        "Issue",
        "r immutably borrows a value",
        Some(k),
        true,
    );
    for (words, yes) in [
        ("r is a shared reference to x", true),
        ("r is a mutable reference to x", false),
        ("r is a shared reference to r", false),
        (
            "The borrow checker keeps x borrowed while r is in use",
            true,
        ),
        (
            "The borrow checker keeps r borrowed while x is in use",
            false,
        ),
    ] {
        probe("own", loan.at, 2, "r", "Issue", words, Some(k), yes);
    }
    probe(
        "own",
        loan.at,
        2,
        "r",
        "Issue",
        "r mutably borrows a value",
        Some(k),
        false,
    );
    probe(
        "own",
        loan.at,
        2,
        "r",
        "Issue",
        "r immutably borrows a resource",
        Some(k),
        false,
    );
    probe(
        "own",
        loan.at,
        2,
        "r",
        "Issue",
        "r immutably borrows a value",
        Some(k + 1),
        false,
    );
    for (name, text) in [
        (
            "pair",
            "x is passed to len by shared reference (as self, implicitly borrowed)",
        ),
        (
            "reserve",
            "x is passed to push by shared reference (as self, implicitly borrowed)",
        ),
    ] {
        let (&k, loan) = body(name).borrows.first_key_value().unwrap();
        probe(name, loan.at, 1, "x", "Issue", text, Some(k), false);
    }

    let (&k, loan) = body("reserve").borrows.first_key_value().unwrap();
    probe(
        "reserve",
        loan.at,
        1,
        "x",
        "Issue",
        "x is passed to push by mutable reference (as self, implicitly borrowed)",
        Some(k),
        true,
    );
    let (&k, loan) = body("formatting")
        .borrows
        .iter()
        .find(|(_, b)| b.base == Some(2))
        .unwrap();
    probe(
        "formatting",
        loan.at,
        2,
        "y",
        "Issue",
        "println! borrows y for formatting through an implicit shared reference",
        Some(k),
        true,
    );
    probe(
        "formatting",
        loan.at,
        2,
        "y",
        "Issue",
        "eprintln! borrows y for formatting through an implicit shared reference",
        Some(k),
        false,
    );
    let (&k, loan) = body("staged").borrows.first_key_value().unwrap();
    for (word, yes) in [("resource", true), ("value", false)] {
        probe(
            "staged",
            loan.at,
            3,
            "b",
            "Issue",
            &format!("The reference being prepared for b immutably borrows a {word}"),
            Some(k),
            yes,
        );
    }
}

// Replay the two assertions on the old panels. Pointer equality in the
// fixtures checks the runtime referent. The MIR issues below are the
// opposite loans, including the new argument to replace (which returns
// the old value). The region still reaches the read on every example.
#[test]
fn identity_rejects_unproved_reads() {
    for (src, local, loan, base, issue, from, to) in [
        (include_str!("../../../../rustviz-plugin/tests/identity_cell_set.rs"), 9, 0, 1, "bb0[8]", "bb3[5]", "bb3[6]"),
        (include_str!("../../../../rustviz-plugin/tests/identity_cell_ptr.rs"), 10, 0, 1, "bb0[8]", "bb3[5]", "bb3[6]"),
        (include_str!("../../../../rustviz-plugin/tests/identity_array.rs"), 9, 0, 1, "bb0[8]", "bb2[6]", "bb2[7]"),
        (include_str!("../../../../rustviz-plugin/tests/identity_vec.rs"), 11, 0, 1, "bb1[1]", "bb5[7]", "bb5[8]"),
        (include_str!("../../../../rustviz-plugin/tests/identity_cell_replace.rs"), 5, 2, 2, "bb1[7]", "bb2[7]", "bb2[8]"),
    ] {
        let wrong = if base == 1 { "a" } else { "b" };
        let end = format!("r's immutable borrow ends; this is the borrow of {wrong}.");
        for (template, predicate, text) in [
            ("borrow.last_holder", "LastHolderUse", "r uses this borrow for the last time here."),
            ("borrow.end", "End", end.as_str()),
        ] {
            let v = loan_record(3, "main", local, "r", loan, base, issue, Some((from, to)), template, predicate, text);
            let result = run(src, &v, &panel(&v)).unwrap();
            let c = &result.counts[template];
            assert_eq!(c.skips.get("reference identity unproven"), Some(&1), "{src} {text} tested {}, {:?}", c.tested, c.skips);
        }
    }
}

// Read the claims as if a producer had asserted them with full support.
// The compiler driver has to reject the false variants on its own.

#[test]
fn cov3_binding_controls() {
    for (case, src) in [
        ("alias", include_str!("../../fixtures/text_claims/cov3/alias.rs")),
        ("branch", include_str!("../../fixtures/text_claims/cov3/branch.rs")),
        ("call", include_str!("../../fixtures/text_claims/cov3/call.rs")),
        ("closure", include_str!("../../fixtures/text_claims/cov3/closure.rs")),
        ("loop", include_str!("../../fixtures/text_claims/cov3/loop.rs")),
        ("replace", include_str!("../../fixtures/text_claims/cov3/replace.rs")),
    ] {
        let bodies = holders::nll_bodies(src).unwrap();
        for function in ["example", "references"] {
            let b = bodies.iter().find(|b| b.mir.function == function).unwrap();
            let m = &b.mir;
            let graph = paths::Graph::new(b, &bodies);
            let probe = |pred: &str, l: u32, at: Loc, end: Option<Loc>, words: &str, yes: bool| {
                let (kind, phase) = match pred {
                    "Arrow" => ("arrow", "At"),
                    "Declaration" => ("header", "Before"),
                    "Argument" | "Join" => ("dot", "Before"),
                    "Install" => ("dot", "AfterNormal"),
                    "Format" | "Drop" | "Issue" | "Scope" | "Last" => ("dot", "At"),
                    "Access" | "AccessMut" | "Receiver" | "ReceiverMut" => ("call", "At"),
                    "Holds" | "Lent" => ("line", "AfterNormal"),
                    "Bracket" if at == (0, 0) => ("bracket", "Before"),
                    "Bracket" => ("bracket", "AfterNormal"),
                    _ => unreachable!(),
                };
                let tpl = match pred {
                    "Receiver" | "ReceiverMut" => String::from("flow.passed"),
                    "Access" | "AccessMut" => String::from("flow.access"),
                    "Arrow" | "Issue" => String::from("borrow.issue"),
                    _ => format!("binding.{}", pred.to_lowercase()),
                };
                let loc = |(bb, i)| format!("bb{bb}[{i}]");
                let pt = loc(at);
                let start = format!("{phase}({pt})");
                let (field, suffix) = match words.split_whitespace().next().unwrap() {
                    "packet.text" | "packet.text's" | "split.text" => (vec![0], ".text"),
                    "packet.meta.0" => (vec![1, 0], ".meta.0"),
                    "packet.meta.1" => (vec![1, 1], ".meta.1"),
                    _ => (vec![], ""),
                };
                let suffix = if words.contains(" packet.text ") {
                    ".text"
                } else if words.contains(" packet.meta.0 ") {
                    ".meta.0"
                } else {
                    suffix
                };
                let slot = format!("{}{suffix}", m.names[&l]);
                let mut v = record(m.id.unwrap(), function, l, &slot, &pt, "yes");
                v["carriers"] = json!({(kind):1});
                let r = &mut v["records"][0];
                r["kind"] = json!(kind);
                r["text"] = json!(words);
                r["range"] = json!([0, words.len()]);
                let c = &mut r["claims"][0];
                c["subject"]["fields"] = json!(field);
                if pred == "Lent" {
                    c["subject"]["issue"] = json!(pt);
                }
                c["audit"] = json!("unassessed");
                c["selected"] = json!([]);
                c["support"]["atoms"] = json!([]);
                c["support"]["yes"] = json!([]);
                c["evidence"] = json!([]);
                c["family"] = json!("State");
                c["predicate"] = json!(format!("State({pred})"));
                if pred == "Last" {
                    c["family"] = json!("Borrow");
                    c["predicate"] = json!("Borrow(LastUse)");
                    if let Some(issue) = end {
                        c["subject"]["issue"] = json!(loc(issue));
                    }
                }
                if matches!(pred, "Issue" | "Arrow") {
                    c["family"] = json!("Borrow");
                    c["predicate"] = json!("Borrow(Issue)");
                    c["subject"]["issue"] = json!(pt);
                    c["subject"]["loan"] = json!(b.issued.iter().find(|(_, p)| *p == at).map(|(k, _)| k));
                }
                if matches!(pred, "Access" | "AccessMut" | "Receiver" | "ReceiverMut") {
                    let mutable = pred.ends_with("Mut");
                    c["family"] = json!("Transfer");
                    c["predicate"] =
                        json!(format!("Transfer(PassedByRef {{ mutable: {mutable}, callee: {pt}, arg: Some(0) }})"));
                    c["subject"]["flow"] = json!({"PassedByRef":{"mutable":mutable,"callee":at,"arg":0}});
                }
                if pred == "Format" {
                    c["family"] = json!("Transfer");
                    c["predicate"] = json!("Transfer(Format)");
                }
                if matches!(pred, "Drop" | "Scope") {
                    c["family"] = json!("Drop");
                    let kind = if pred == "Scope" {
                        "ScopeEnd"
                    } else if field.is_empty() {
                        "Whole"
                    } else {
                        "Field"
                    };
                    c["predicate"] = json!(format!("Drop({kind})"));
                }
                c["template"] = json!(tpl);
                c["witness"] = json!(format!("Point({start})"));
                c["marks"] = json!([format!("Operand({pt})")]);
                if matches!(pred, "Holds" | "Lent" | "Bracket" | "Declaration" | "Join") {
                    c["kind"] = json!("State");
                }
                if matches!(pred, "Holds" | "Lent" | "Bracket") {
                    c["marks"] = json!(["Stroke { lane: LaneId(0), from: SiteId(1), to: SiteId(2) }"]);
                    if let Some(stop) = end {
                        c["window"] = json!("Throughout");
                        c["witness"] = json!(format!(
                            "DrawnSpan {{ from: {start}, to: [Before({})], avoid: [], arms: [] }}",
                            loc(stop)
                        ));
                    }
                }
                let svg = panel(&v).replace("kind=\"dot\"", &format!("kind=\"{kind}\""));
                if pred.starts_with("Access") {
                    let (first, second) = words.split_once(". ").unwrap();
                    let before = format!("{first}.");
                    let record = &mut v["records"][0];
                    record["text"] = json!(second);
                    record["range"] = json!([before.len() + 1, words.len()]);
                    record["clause"] = json!(1);
                    record["claims"][0]["subject"]["antecedent"] = json!(before);
                    let mut lead = record.clone();
                    lead["text"] = json!(before);
                    lead["range"] = json!([0, before.len()]);
                    lead["clause"] = json!(0);
                    lead["claims"] = json!([]);
                    lead["slots"] = json!([]);
                    v["unbound"] = json!({"call":1});
                    v["records"].as_array_mut().unwrap().insert(0, lead);
                    let bad = svg.replace("is passed", "IS passed");
                    assert!(surface::visit(&v, ["<svg/>", &bad], |_| Ok(())).is_err());
                }
                // Replay the surface check using one independent compiler
                // graph for the positive and negative controls of this body.
                let mut checked = false;
                surface::visit(&v, ["<svg/>", &svg], |r| {
                    if r.claims.is_empty() {
                        return Ok(());
                    }
                    let [c] = r.claims.as_slice() else { panic!("one claim") };
                    let [slot] = r.slots.as_deref().unwrap() else {
                        panic!("one subject")
                    };
                    let obs = witness::parse(&c.witness).unwrap();
                    c.validate(&obs, &r.kind)?;
                    let verdict = evaluate(&graph, c, &obs, &r, &slot.text);
                    let pass = matches!(verdict, Verdict::Pass(_));
                    eprintln!("{case} {pred} _{l} {pt} {} -> {end:?} | {words} => {pass}", m.steps[&at].stmt);
                    assert_eq!(pass, yes, "{case} {pred} {words}");
                    checked = true;
                    Ok(())
                })
                .unwrap();
                assert!(checked);
            };
            if function == "references" {
                let local = |name: &str| *m.names.iter().find(|(_, s)| *s == name).unwrap().0;
                let assigned = |l| {
                    *m.steps
                        .iter()
                        .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == l))
                        .unwrap()
                        .0
                };
                let root = local("view");
                let at = assigned(root);
                let read = Some(assigned(local("size")));
                let late = Some(assigned(local("stale")));
                let direct = "view holds an immutable reference; it can read the borrowed resource. view is a shared reference to word";
                probe("Holds", root, at, read, direct, true);
                probe("Holds", root, at, late, direct, false);
                probe("Holds", root, at, read, &direct.replace("word", "backup"), false);
                probe(
                    "Bracket",
                    root,
                    at,
                    read,
                    "view holds an immutable reference. view is a shared reference to word",
                    true,
                );
                probe(
                    "Bracket",
                    root,
                    at,
                    late,
                    "view holds an immutable reference. view is a shared reference to word",
                    false,
                );
                let len = read.unwrap();
                let push = *m.steps.iter().find(|(_, s)| s.operation.ends_with("::push")).unwrap().0;
                let reborrow = |at| {
                    let receiver = m.steps[&at].inputs[0].local;
                    *m.steps
                        .range((at.0, 0)..at)
                        .rev()
                        .find(|(_, s)| s.defs.contains(&receiver))
                        .unwrap()
                        .0
                };
                let shared_call =
                    "A shared reference through view is passed to len (as self). len may read through it.";
                let mut_call = "A mutable reference through editor is passed to push (as self). push may read or write through it.";
                let editor = local("editor");
                for (pred, point) in [("Issue", reborrow(len)), ("Receiver", len)] {
                    probe(pred, root, point, None, shared_call, true);
                    probe(pred, editor, point, None, &shared_call.replace("view", "editor"), false);
                    probe(pred, root, point, None, &shared_call.replace("read", "read or write"), false);
                    probe(pred, root, point, None, &shared_call.replace("len", "clear"), false);
                }
                for (pred, point) in [("Issue", reborrow(push)), ("ReceiverMut", push)] {
                    probe(pred, editor, point, None, mut_call, true);
                    probe(pred, root, point, None, &mut_call.replace("editor", "view"), false);
                    probe(pred, editor, point, None, &mut_call.replace("mutable", "shared"), false);
                }
                let last = "This is the last use of this reference in view on this path.";
                probe("Last", root, reborrow(len), Some(at), last, true);
                probe("Last", root, reborrow(len), None, last, false);
                probe("Last", root, reborrow(len), Some(at), &last.replace("reference", "value"), false);
                probe("Last", root, len, Some(at), last, false);
                probe("Last", editor, reborrow(push), Some(assigned(editor)), &last.replace("view", "editor"), false);
                let word = local("word");
                let clear = *m
                    .steps
                    .iter()
                    .find(|(_, s)| s.operation.ends_with("::clear"))
                    .unwrap()
                    .0;
                let initial = assigned(local("initial"));
                let shared =
                    "word is passed to len by shared reference (as self, implicitly borrowed). len may read it";
                let unique = "word is passed to clear by mutable reference (as self, implicitly borrowed). clear may read or write it";
                probe("Access", word, initial, None, shared, true);
                probe("Access", word, initial, None, &shared.replace("may read", "may read or write"), false);
                probe("AccessMut", word, clear, None, unique, true);
                probe("AccessMut", word, clear, None, &unique.replace("mutable", "shared"), false);
                probe("Access", root, len, None, shared_call.trim_end_matches('.'), true);
                probe("Access", root, len, None, &shared_call.replace("read through it.", "read it"), false);
                probe("AccessMut", editor, push, None, mut_call.trim_end_matches('.'), true);
                probe("AccessMut", editor, push, None, &mut_call.replace("push may", "len may"), false);
                let shared = "word's resource is being shared by one or more variables. view holds a shared borrow";
                probe("Lent", word, at, read, shared, true);
                probe("Lent", word, at, late, shared, false);
                probe("Lent", word, at, read, &shared.replace("view", "editor"), false);
                let edit = assigned(local("editor"));
                let length = Some(assigned(local("length")));
                let title = "editor holds a mutable reference; it can read and write the borrowed resource. editor is a mutable reference to word";
                probe("Holds", editor, edit, Some(reborrow(length.unwrap())), title, true);
                probe("Holds", editor, edit, length, title, false);
                probe("Holds", editor, edit, Some(push), title, false);
                probe("Holds", editor, edit, Some(reborrow(length.unwrap())), &title.replace("word", "backup"), false);
                let exclusive =
                    "word's resource is mutably borrowed by editor; word can't be used until the borrow ends";
                probe("Lent", word, edit, length, exclusive, true);
                probe("Lent", word, edit, late, exclusive, false);
                probe("Lent", word, at, read, exclusive, false);
                let entry = (0, 0);
                let exit = Some(*m.steps.iter().find(|(_, s)| s.flag == "return").unwrap().0);
                probe("Bracket", 1, entry, exit, "incoming holds an immutable reference. incoming is a shared reference to the caller's value (initially *incoming)", true);
                probe("Bracket", 2, entry, exit, "changed holds an immutable reference. changed is a shared reference to the caller's value (initially *changed)", false);
                probe("Bracket", 3, entry, exit, "exclusive holds a mutable reference. exclusive is a mutable reference to the caller's value (initially *exclusive)", true);
                probe("Bracket", 3, entry, exit, "exclusive holds an immutable reference. exclusive is a shared reference to the caller's value (initially *exclusive)", false);
                continue;
            }
            // _1 and _2 are by-value arguments. _3 is a mutable u32, _4 a
            // String installed only if From::from returns. Use the whole span
            // across each program's updates and a second one beyond storage death.
            let entry = (0, 0);
            let store = (0, 1);
            let call = (0, 4);
            let find = |stmt: &str| *m.steps.iter().find(|(_, s)| s.stmt == stmt).unwrap().0;
            let dead = find("StorageDead(_3);");
            let exit = find("return;");
            probe("Declaration", 3, entry, None, "slot, mutable", true);
            probe("Declaration", 3, entry, None, "slot, immutable", false);
            probe("Declaration", 4, entry, None, "owned, immutable", true);
            probe("Argument", 1, entry, None, "count is a copy of the caller's value", true);
            probe("Argument", 2, entry, None, "data acquires ownership from the caller", true);
            probe("Argument", 2, entry, None, "data is a copy of the caller's value", false);
            probe("Argument", 3, entry, None, "slot is a copy of the caller's value", false);
            probe("Install", 3, store, None, "slot is bound to a copyable value", true);
            probe("Install", 4, call, None, "owned acquires ownership of a resource", true);
            probe("Install", 4, call, None, "owned is bound to a copyable value", false);
            probe("Install", 4, call, None, "owned receives the value returned by String::from", true);
            probe("Install", 4, call, None, "owned receives the value returned by String::new", false);
            probe("Install", 3, store, None, "slot receives the value returned by String::from", false);
            let drop_at = |l| {
                *m.steps
                    .iter()
                    .find(|(_, s)| s.operands.iter().any(|(v, k, _)| *v == l && k == "Drop"))
                    .unwrap()
                    .0
            };
            probe("Drop", 4, drop_at(4), None, "owned goes out of scope. Its resource is dropped.", true);
            // Pre-elaboration MIR still contains Drop(_2) in the branch
            // case. On the arm moving data to other it will not run.
            probe("Drop", 2, drop_at(2), None, "data goes out of scope. Its resource is dropped.", case != "branch");
            probe("Drop", 2, drop_at(4), None, "data goes out of scope. Its resource is dropped.", false);
            probe("Drop", 4, call, None, "owned goes out of scope. Its resource is dropped.", false);
            probe("Install", 4, store, None, "owned acquires ownership of a resource", false);
            probe("Holds", 3, store, Some(dead), "slot holds a copyable value", true);
            probe("Holds", 3, store, Some(exit), "slot holds a copyable value", false);
            probe("Holds", 3, entry, None, "slot holds a copyable value", false);
            probe("Holds", 4, call, None, "owned holds a copyable value", false);
            let local = |name: &str| *m.names.iter().find(|(_, s)| *s == name).unwrap().0;
            let installed = |l| {
                *m.steps
                    .iter()
                    .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == l))
                    .unwrap()
                    .0
            };
            let direct = |name| {
                *m.steps
                    .iter()
                    .find(|(_, s)| s.operation == format!("call:{name}"))
                    .unwrap()
                    .0
            };
            let inspect = direct("inspect");
            let adjust = direct("adjust");
            let read = "slot is passed to inspect by shared reference. inspect may read it";
            let write = "slot is passed to adjust by mutable reference. adjust may read or write it";
            probe("Access", 3, inspect, None, read, true);
            probe("Access", 3, inspect, None, &read.replace("may read", "may read or write"), false);
            probe("Access", 1, inspect, None, &read.replace("slot", "count"), false);
            probe("AccessMut", 3, adjust, None, write, true);
            probe("AccessMut", 3, adjust, None, &write.replace("adjust may", "inspect may"), false);
            probe("AccessMut", 3, inspect, None, write, false);
            let packet = local("packet");
            let focus = local("focus");
            let duplicate = local("duplicate");
            let begin = installed(focus);
            let writer = local("writer");
            for (holder, adjective, kind) in [(focus, "Immutable", "shared"), (writer, "Mutable", "mutable")] {
                let at = installed(holder);
                let name = &m.names[&holder];
                let arrow = format!("{adjective} borrow from packet.text to {name}");
                let dot = format!("{name} is a {kind} reference to packet.text.");
                probe("Arrow", packet, at, None, &arrow, true);
                probe("Arrow", packet, at, None, &arrow.replace(".text", ".meta.0"), false);
                probe("Arrow", packet, at, None, &arrow.replace(name, "duplicate"), false);
                probe("Issue", holder, at, None, &dot, true);
                probe("Issue", holder, at, None, &dot.replace(".text", ".meta.0"), false);
            }
            let copy = installed(duplicate);
            let lent = "packet.text's resource is being shared by one or more variables. focus holds a shared borrow";
            probe("Lent", packet, begin, Some(copy), lent, true);
            probe("Lent", packet, begin, Some(copy), &lent.replace("focus", "duplicate"), false);
            probe("Lent", packet, begin, Some(exit), lent, false);
            let after = installed(local("result"));
            let read = Some(installed(local("size")));
            let title = "focus holds an immutable reference. focus is a shared reference to packet.text";
            probe("Bracket", focus, begin, Some(copy), title, true);
            probe("Bracket", focus, begin, Some(copy), &title.replace(".text", ".meta"), false);
            let copied = title.replace("focus", "duplicate");
            probe("Bracket", duplicate, copy, read, &copied, true);
            probe("Bracket", duplicate, after, read, &copied, true);
            probe("Bracket", duplicate, after, read, &copied.replace("packet.text", "owned"), false);
            probe("Bracket", duplicate, begin, read, &copied, false);
            probe("Bracket", duplicate, copy, Some(exit), &copied, false);
            let split = local("split");
            let empty = local("empty");
            let moved = local("moved");
            let moved_at = installed(moved);
            probe("Install", 3, store, None, "Copy from count to slot.", true);
            probe("Install", 3, store, None, "Move from count to slot.", false);
            probe("Install", 3, store, None, "Copy from data to slot.", false);
            probe("Install", moved, moved_at, None, "Move from original to moved.", true);
            probe("Install", moved, moved_at, None, "Copy from original to moved.", false);
            probe("Install", moved, moved_at, None, "Move from data to moved.", false);
            for name in ["values", "repeated"] {
                let v = local(name);
                probe("Install", v, installed(v), None, &format!("{name} receives the value created by vec!."), true);
                probe(
                    "Install",
                    v,
                    installed(v),
                    None,
                    &format!("{name} receives the value returned by Vec::new"),
                    false,
                );
            }
            probe("Install", empty, installed(empty), None, "empty receives the value created by vec!.", false);
            let cell = local("cell");
            probe("Install", cell, installed(cell), None, "cell receives the value returned by RefCell::new", true);
            probe("Install", cell, installed(cell), None, "cell receives the value returned by Cell::new", false);
            let made = installed(packet);
            let until = Some(drop_at(packet));
            probe("Scope", 3, dead, None, "slot goes out of scope", true);
            probe("Scope", 3, exit, None, "slot goes out of scope", false);
            probe("Scope", 3, store, None, "slot goes out of scope", false);
            probe("Scope", packet, drop_at(packet), None, "packet.meta.0 goes out of scope", true);
            probe("Scope", packet, drop_at(4), None, "packet.meta.0 goes out of scope", false);
            probe(
                "Drop",
                packet,
                drop_at(packet),
                None,
                "packet.text goes out of scope. Its resource is dropped as part of packet.",
                true,
            );
            probe(
                "Drop",
                packet,
                drop_at(packet),
                None,
                "packet.text goes out of scope. Its resource is dropped as part of split.",
                false,
            );
            probe(
                "Drop",
                packet,
                drop_at(packet),
                None,
                "packet.meta.0 goes out of scope. Its resource is dropped as part of packet.",
                false,
            );
            probe(
                "Drop",
                split,
                drop_at(split),
                None,
                "split.text goes out of scope. Its resource is dropped as part of split.",
                false,
            );
            probe("Install", packet, made, None, "packet receives the value returned by build", true);
            probe("Install", packet, made, None, "packet receives the value returned by example", false);
            probe("Install", empty, installed(empty), None, "empty receives the value returned by Vec::new", true);
            probe("Install", empty, installed(empty), None, "empty receives the value returned by String::new", false);
            probe("Install", packet, made, None, "packet.text acquires ownership of a resource", true);
            probe("Install", packet, made, None, "packet.meta.1 acquires ownership of a resource", false);
            probe("Holds", packet, made, until, "packet.text is the owner of the resource", true);
            probe("Holds", packet, made, until, "packet.text holds a copyable value", false);
            probe("Holds", packet, made, until, "packet.meta.0 holds a copyable value", true);
            probe("Holds", packet, made, until, "packet.meta.1 is the owner of the resource", false);
            let extracted = local("extracted");
            let part = local("part");
            let snapshot = installed(local("snapshot"));
            let last = "This is the last use of this value in part on this path.";
            probe("Last", part, snapshot, None, last, true);
            probe("Last", part, installed(part), None, last, false);
            probe("Last", part, snapshot, None, &last.replace("value", "reference"), false);
            let joined = "On every path that reaches this point, duplicate holds a shared reference";
            probe("Join", duplicate, after, None, joined, true);
            probe("Join", duplicate, after, None, &joined.replace("shared", "mutable"), false);
            probe("Join", duplicate, begin, None, joined, false);
            let extract = installed(extracted);
            probe("Install", extracted, extract, None, "Move from split.text to extracted.", true);
            probe("Install", extracted, extract, None, "Copy from split.text to extracted.", false);
            probe("Install", extracted, extract, None, "Move from split.meta.1 to extracted.", false);
            probe("Install", part, installed(part), None, "Copy from split.meta.0 to part.", true);
            probe("Install", part, installed(part), None, "Copy from split.meta.1 to part.", false);
            probe("Holds", split, installed(split), Some(extract), "split.text is the owner of the resource", true);
            probe("Holds", split, extract, None, "split.text is the owner of the resource", false);
            probe("Holds", split, installed(split), Some(exit), "split.text is the owner of the resource", false);
            probe("Join", 3, made, None, "On every path that reaches this point, slot holds a value", true);
            probe("Join", 3, made, None, "On every path that reaches this point, slot holds a resource", false);
            probe("Join", 3, exit, None, "On every path that reaches this point, slot holds a value", false);
            probe(
                "Join",
                2,
                made,
                None,
                "On every path that reaches this point, data holds a resource",
                case != "branch",
            );
            let fmt: Vec<_> = m
                .steps
                .iter()
                .filter_map(|(&at, s)| {
                    (s.format_macro.as_deref() == Some("println")
                        && s.operation.starts_with("call:core::fmt::rt::Argument::"))
                    .then_some(at)
                })
                .collect();
            assert_eq!(fmt.len(), 3);
            let third = fmt[2];
            let issued = *m
                .steps
                .range(..third)
                .rev()
                .find(|(_, s)| s.operation == "ref" && s.inputs[0].local == packet && s.inputs[0].path == "_.0")
                .unwrap()
                .0;
            for (pred, at) in [("Issue", issued), ("Receiver", third), ("Format", third)] {
                let title = if pred == "Format" {
                    "A shared reference to packet.text is passed to println!."
                } else {
                    "println! borrows packet.text for formatting through an implicit shared reference, so packet.text isn't moved."
                };
                probe(pred, packet, at, None, title, true);
                probe(pred, packet, at, None, &title.replace("packet.text", "packet.meta.0"), false);
                probe(pred, packet, at, None, &title.replace("println!", "eprint!"), false);
                probe(pred, packet, fmt[1], None, title, false);
            }
            probe("Format", 3, fmt[0], None, "A shared reference to slot is passed to println!.", true);
            probe("Format", 4, fmt[1], None, "A shared reference to owned is passed to println!.", true);
            probe("Format", 4, fmt[0], None, "A shared reference to owned is passed to println!.", false);
            probe("Format", 3, fmt[0], None, "A shared reference to slot is passed to eprint!.", false);
            probe("Format", 3, fmt[0], None, "A mutable reference to slot is passed to println!.", false);
        }
    }
}

#[path = "cov3b.rs"]
mod cov3b;

// The two fields share one pre-elaboration Drop. Only parts.0 can
// have been moved. Replaying the same guard for parts.1 must fail.
#[test]
fn cov3c_drop_flag_is_place_specific() {
    let src = include_str!("../../fixtures/text_claims/cov3c/arms.rs")
        .replace("include!(\"exercise.inc\");", include_str!("../../fixtures/text_claims/cov3c/exercise.inc"));
    let bodies = holders::nll_bodies(&src).unwrap();
    let b = bodies.iter().find(|b| b.mir.function == "flags").unwrap();
    let graph = paths::Graph::new(b, &bodies);
    let m = &b.mir;
    let (&local, _) = m.names.iter().find(|(_, name)| *name == "parts").unwrap();
    let (&(bb, index), _) = m.steps.iter().find(|(at, s)| {
        b.succ.contains_key(at) && s.parts.iter().any(|(l, k, p)| *l == local && k == "Drop" && p == "_")
    }).unwrap();
    let at = format!("bb{bb}[{index}]");
    for (field, flag, pass) in [(0, true, true), (1, true, false), (0, false, false)] {
        let slot = format!("parts.{field}");
        let words = if flag {
            format!("{slot} goes out of scope. Any initialized resource still held here is dropped; a runtime drop flag allows the drop only if a value remains initialized.")
        } else {
            format!("{slot} goes out of scope. Its resource is dropped as part of parts.")
        };
        let mut v = record(m.id.unwrap(), &m.function, local, &slot, &at, "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(words);
        r["range"] = json!([0, words.len()]);
        let c = &mut r["claims"][0];
        c["subject"]["fields"] = json!([field]);
        c["family"] = json!("Drop");
        c["template"] = json!("binding.drop");
        c["predicate"] = json!("Drop(Field)");
        c["marks"] = json!([format!("Operand({at})")]);
        c["audit"] = json!("unassessed");
        c["selected"] = json!([]);
        c["support"]["atoms"] = json!([]);
        c["support"]["yes"] = json!([]);
        c["evidence"] = json!([]);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph, c, &obs, &r, &slot);
            assert_eq!(matches!(verdict, Verdict::Pass(_)), pass, "{slot} {words} {verdict:?}");
            Ok(())
        }).unwrap();
    }
}

// Ver20 checker soundness pin: when a loan is issued and released on an earlier
// arm before a later join release, "was made" MUST fail ("loan expired before
// join") while "is still live" passes.
#[test]
fn neon1_was_made_vs_still_live_oracle_soundness() {
    let src = include_str!("../../../../rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs");
    let bodies = holders::nll_bodies(src).unwrap();
    let b = bodies.iter().find(|b| b.mir.function == "main").unwrap();
    let graph = paths::Graph::new(b, &bodies);
    let m = &b.mir;
    let (&a_local, _) = m.names.iter().find(|(_, n)| *n == "a").unwrap();
    let (&loan_id, loan) = b.borrows.iter().find(|(_, l)| l.base == Some(a_local)).unwrap();
    let region = &b.regions[&loan.region];
    // Find the later join exit edge where the loan drops out of scope after
    // another path already released it (max block id is the post-join exit).
    let (&end_loc, to_loc) = b
        .succ
        .iter()
        .filter_map(|(from, succs)| {
            (from.0 != loan.at.0 && region.contains(from))
                .then(|| succs.iter().find(|s| !region.contains(s)).map(|&to| (from, to)))
                .flatten()
        })
        .max_by_key(|(from, _)| *from)
        .unwrap();
    let witness = format!(
        "Edge(bb{}[{}], bb{}[{}])",
        end_loc.0, end_loc.1, to_loc.0, to_loc.1
    );
    let issue = format!("bb{}[{}]", loan.at.0, loan.at.1);
    for (phrase, expect_pass, expect_fail) in [
        ("On paths where this shared borrow of a is still live, it ends here; that loan no longer restricts access.", true, false),
        ("On paths where this shared borrow of a was made, it ends here; that loan no longer restricts access.", false, true),
    ] {
        let mut v = record(m.id.unwrap(), &m.function, a_local, "a", "bb0[0]", "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(phrase);
        r["range"] = json!([0, phrase.len()]);
        let c = &mut r["claims"][0];
        c["family"] = json!("Borrow");
        c["template"] = json!("borrow.end");
        c["predicate"] = json!("Borrow(End)");
        c["witness"] = json!(witness);
        c["marks"] = json!(["DotEffect(SiteId(1))"]);
        c["subject"]["loan"] = json!(loan_id);
        c["subject"]["origin"] = json!({"local": a_local, "projection": []});
        c["subject"]["issue"] = json!(issue);
        c["audit"] = json!("unassessed");
        c["selected"] = json!([]);
        c["support"]["atoms"] = json!([]);
        c["support"]["yes"] = json!([]);
        c["evidence"] = json!([]);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph, c, &obs, &r, "a");
            assert_eq!(matches!(verdict, Verdict::Pass(_)), expect_pass, "{phrase}: {verdict:?}");
            assert_eq!(matches!(verdict, Verdict::Fail(_)), expect_fail, "{phrase}: {verdict:?}");
            Ok(())
        }).unwrap();
    }
}

// Step 5 soundness pin: a qualified binding.install range passes with
// complete=true ONLY under the true branch qualifier and fails/skips if flipped
// to the opposite branch.
#[test]
fn neon1_qualified_binding_rejects_opposite_arm() {
    let src = r#"
fn demo(flag: bool) -> i32 {
    let mut x = 0;
    if flag {
        x = 1;
    } else {
        x = 2;
    }
    x
}
"#;
    let bodies = holders::nll_bodies(src).unwrap();
    let b = bodies.iter().find(|b| b.mir.function == "demo").unwrap();
    let graph = paths::Graph::new(b, &bodies);
    let m = &b.mir;
    let (&x_local, _) = m.names.iter().find(|(_, n)| *n == "x").unwrap();
    // Find the store `x = const 1_i32;` inside the `if` arm.
    let (&at, _) = m
        .steps
        .iter()
        .find(|(_, s)| s.defs.contains(&x_local) && s.stmt.contains("const 1_i32"))
        .unwrap();
    let loc_s = format!("bb{}[{}]", at.0, at.1);
    for (qual, expect_pass) in [("On the If path", true), ("On the Else path", false)] {
        let body_text = "x is assigned a new value.";
        let mut v = record(m.id.unwrap(), &m.function, x_local, "x", &loc_s, "yes");
        {
            let r = &mut v["records"][0];
            r["text"] = json!(body_text);
            let c = &mut r["claims"][0];
            c["family"] = json!("State");
            c["template"] = json!("binding.install");
            c["predicate"] = json!("State(Install)");
            c["witness"] = json!(format!("Point(AfterNormal({loc_s}))"));
            c["marks"] = json!([format!("Operand({loc_s})")]);
            c["audit"] = json!("unassessed");
            c["selected"] = json!([]);
            c["support"]["atoms"] = json!([]);
            c["support"]["yes"] = json!([]);
            c["evidence"] = json!([]);
        }
        restrict(&mut v, qual);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph, c, &obs, &r, "x");
            assert_eq!(matches!(verdict, Verdict::Pass(_)), expect_pass, "{qual}: {verdict:?}");
            Ok(())
        }).unwrap();
    }
}

// Nested boolean arm qualifiers ("On the Else / If path") must require the
// exact strictly-nested switch chain: pass on the true path, and never pass on
// a wrong outer/inner arm or when dropping the enclosing outer arm.
#[test]
fn neon2_nested_bool_qualifier_soundness() {
    let src = r#"
fn demo(a: bool, b: bool) -> i32 {
    let mut x = 0;
    if a {
        x = 1;
    } else if b {
        x = 2;
    } else {
        x = 3;
    }
    x
}
"#;
    let bodies = holders::nll_bodies(src).unwrap();
    let b = bodies.iter().find(|b| b.mir.function == "demo").unwrap();
    let graph = paths::Graph::new(b, &bodies);
    let m = &b.mir;
    let (&x_local, _) = m.names.iter().find(|(_, n)| *n == "x").unwrap();
    let (&at, _) = m
        .steps
        .iter()
        .find(|(_, s)| s.defs.contains(&x_local) && s.stmt.contains("const 2_i32"))
        .unwrap();
    let loc_s = format!("bb{}[{}]", at.0, at.1);
    for (qual, expect_pass) in [
        ("On the Else / If path", true),
        ("On the Else / Else path", false),
        ("On the If / If path", false),
        ("On the If path", false),
    ] {
        let body_text = "x is assigned a new value.";
        let mut v = record(m.id.unwrap(), &m.function, x_local, "x", &loc_s, "yes");
        {
            let r = &mut v["records"][0];
            r["text"] = json!(body_text);
            let c = &mut r["claims"][0];
            c["family"] = json!("State");
            c["template"] = json!("binding.install");
            c["predicate"] = json!("State(Install)");
            c["witness"] = json!(format!("Point(AfterNormal({loc_s}))"));
            c["marks"] = json!([format!("Operand({loc_s})")]);
            c["audit"] = json!("unassessed");
            c["selected"] = json!([]);
            c["support"]["atoms"] = json!([]);
            c["support"]["yes"] = json!([]);
            c["evidence"] = json!([]);
        }
        restrict(&mut v, qual);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph, c, &obs, &r, "x");
            assert_eq!(matches!(verdict, Verdict::Pass(_)), expect_pass, "{qual}: {verdict:?}");
            Ok(())
        }).unwrap();
    }
}

// Astra review soundness pin: on a loop back-edge that revisits the end edge
// after `a`'s loan has already expired without reissue (`r = &b;`), the
// "was made" guard is FALSE on the revisit and must Fail, whereas the
// "is still live" guard remains true and Passes.
#[test]
fn neon2_loop_backedge_revisit_soundness() {
    let src = r#"
fn read(_: &i32) {}
fn main2(a: i32, b: i32, stop: fn() -> bool) {
    let mut r = &a;
    loop {
        read(r);
        if stop() { break }
        r = &b;
    }
}
"#;
    let bodies = holders::nll_bodies(src).unwrap();
    let b = bodies.iter().find(|b| b.mir.function == "main2").unwrap();
    let graph = paths::Graph::new(b, &bodies);
    let m = &b.mir;
    let (&a_local, _) = m.names.iter().find(|(_, n)| *n == "a").unwrap();
    let (&loan_id, loan) = b.borrows.iter().find(|(_, l)| l.base == Some(a_local)).unwrap();
    let region = &b.regions[&loan.region];
    let (&end_loc, to_loc) = b
        .succ
        .iter()
        .filter_map(|(from, succs)| {
            (from.0 != loan.at.0 && region.contains(from))
                .then(|| succs.iter().find(|s| !region.contains(s)).map(|&to| (from, to)))
                .flatten()
        })
        .max_by_key(|(from, _)| *from)
        .unwrap();
    let witness = format!(
        "Edge(bb{}[{}], bb{}[{}])",
        end_loc.0, end_loc.1, to_loc.0, to_loc.1
    );
    let issue = format!("bb{}[{}]", loan.at.0, loan.at.1);
    for (phrase, expect_pass, expect_fail) in [
        ("On paths where this shared borrow of a is still live, it ends here; that loan no longer restricts access.", true, false),
        ("On paths where this shared borrow of a was made, it ends here; that loan no longer restricts access.", false, true),
    ] {
        let mut v = record(m.id.unwrap(), &m.function, a_local, "a", "bb0[0]", "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(phrase);
        r["range"] = json!([0, phrase.len()]);
        let c = &mut r["claims"][0];
        c["family"] = json!("Borrow");
        c["template"] = json!("borrow.end");
        c["predicate"] = json!("Borrow(End)");
        c["witness"] = json!(witness);
        c["marks"] = json!(["DotEffect(SiteId(1))"]);
        c["subject"]["loan"] = json!(loan_id);
        c["subject"]["origin"] = json!({"local": a_local, "projection": []});
        c["subject"]["issue"] = json!(issue);
        c["audit"] = json!("unassessed");
        c["selected"] = json!([]);
        c["support"]["atoms"] = json!([]);
        c["support"]["yes"] = json!([]);
        c["evidence"] = json!([]);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph, c, &obs, &r, "a");
            assert_eq!(matches!(verdict, Verdict::Pass(_)), expect_pass, "{phrase}: {verdict:?}");
            assert_eq!(matches!(verdict, Verdict::Fail(_)), expect_fail, "{phrase}: {verdict:?}");
            Ok(())
        }).unwrap();
    }
}

// Conditional transfer verification in fam2a: a qualified move claim must Pass
// on the arm that actually moves `a` into `out`, and Fail on the opposite arm
// where `out` receives `b` instead of `a`.
#[test]
fn neon2_fam2a_conditional_transfer_soundness() {
    let src_join = r#"
fn pick_join(cond: bool) -> String {
    let a = String::new();
    let b = String::new();
    let tmp = if cond { a } else { let _other = a; b };
    let out = tmp;
    out
}
"#;
    let bodies2 = holders::nll_bodies(src_join).unwrap();
    let b2 = bodies2.iter().find(|b| b.mir.function == "pick_join").unwrap();
    let graph2 = paths::Graph::new(b2, &bodies2);
    let m2 = &b2.mir;
    let (&a2, _) = m2.names.iter().find(|(_, n)| *n == "a").unwrap();
    let (&out2, _) = m2.names.iter().find(|(_, n)| *n == "out").unwrap();
    let (&join_at, _) = m2
        .steps
        .iter()
        .find(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == out2) && !s.inputs.is_empty())
        .unwrap();
    let j_witness = format!("bb{}[{}]", join_at.0, join_at.1);
    let j_mark = format!("Operand(bb{}[{}])", join_at.0, join_at.1);
    for (qual, expect_pass, expect_fail) in [
        ("On the If path", true, false),
        ("On the Else path", false, true),
    ] {
        let phrase = "Move from a to out.";
        let mut v = record(m2.id.unwrap(), &m2.function, a2, "a", &j_witness, "yes");
        let r = &mut v["records"][0];
        r["text"] = json!(phrase);
        r["range"] = json!([0, phrase.len()]);
        let c = &mut r["claims"][0];
        c["family"] = json!("Transfer");
        c["template"] = json!("flow.moved");
        c["predicate"] = json!(format!("Transfer(Moved {{ from: _{a2}, to: Some({out2}), part: false, callee: None }})"));
        c["marks"] = json!([j_mark]);
        c["stated"]["force"] = json!("Conditional");
        c["subject"]["flow"] = json!({"Moved": {"from": {"local": a2, "projection": []}, "to": out2, "part": false, "callee": null}});
        c["audit"] = json!("unassessed");
        c["selected"] = json!([]);
        c["support"]["atoms"] = json!([]);
        c["support"]["yes"] = json!([]);
        c["evidence"] = json!([]);
        restrict(&mut v, qual);
        surface::visit(&v, ["<svg/>", &panel(&v)], |r| {
            let c = &r.claims[0];
            let obs = witness::parse(&c.witness).unwrap();
            c.validate(&obs, &r.kind)?;
            let verdict = evaluate(&graph2, c, &obs, &r, "a");
            assert_eq!(matches!(verdict, Verdict::Pass(_)), expect_pass, "{qual}: {verdict:?}");
            assert_eq!(matches!(verdict, Verdict::Fail(_)), expect_fail, "{qual}: {verdict:?}");
            Ok(())
        })
        .unwrap();
    }
}
