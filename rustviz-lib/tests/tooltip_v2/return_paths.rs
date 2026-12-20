//! Check the final pointer target in both styles. StorageDead can
//! remove a loan from the borrow set inside the inferred region.
use super::*;

fn both(svg: &str, key: &str, expected: &[&str], forbidden: &[&str]) {
    let document = Document::parse(svg).unwrap();
    let mut matches = document.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|s| s.starts_with(key))
            && n.attribute(replay::TEXT).is_some()
    });
    let node = matches.next().unwrap_or_else(|| panic!("missing {key}"));
    assert!(matches.next().is_none(), "ambiguous {key}");
    for style in [replay::TEXT, replay::BRIEF] {
        let words = node.attribute(style).unwrap();
        for phrase in expected {
            assert!(
                words.contains(phrase),
                "{key} {style} missing {phrase} in {words}"
            );
        }
        for phrase in forbidden {
            assert!(
                !words.contains(phrase),
                "{key} {style} says {phrase} in {words}"
            );
        }
    }
}

fn fixture(name: &str) -> String {
    render(tempfile::tempdir().unwrap().path(), name).0
}

fn inline(name: &str, source: &str) -> String {
    render_source(tempfile::tempdir().unwrap().path(), name, source, false).0
}

#[test]
fn returning_a_parameter_keeps_the_reborrow_valid() {
    // _2 = &mut *_1, _0 = &mut *_2, StorageDead(_2), Return.
    let svg = fixture("issue_1909_reborrow_return");
    both(
        &svg,
        "s>caller@L2:arrow",
        &[
            "mutable",
            "*s",
            "through the temporary",
            "reference stays valid",
        ],
        &["borrow of s ends", "s is free", "reference expires"],
    );
}

#[test]
fn a_join_can_have_two_different_return_sources() {
    // Different definitions of the staging slot, then one _0 write.
    let svg = fixture("return_tail_if_mutref_param");
    for (source, path, other) in [
        ("m", "When c is true", "n"),
        ("n", "In the else branch", "m"),
    ] {
        both(
            &svg,
            &format!("{source}>caller@L5:arrow"),
            &[
                path,
                &format!("mutable reborrow through {source}"),
                "through the temporary",
                "reference stays valid",
            ],
            &[&format!("through {other}."), "borrow ends"],
        );
    }
}

#[test]
fn a_projected_arm_and_a_parameter_reach_the_same_return() {
    // On the first edge only, _8 borrows (*_1).s. On the second,
    // _5 borrows *_3 instead. The temporary killed after _0 is _4.
    let svg = fixture("return_reborrow_tail_784");
    both(
        &svg,
        "self@b15_p6.s@L45:dot",
        &[
            "When c is true",
            "self.s",
            "caller receives a mutable reborrow",
            "through the temporary",
        ],
        &["through other", "borrow of self.s ends"],
    );
    both(
        &svg,
        "other@b15_p2>caller@L45:arrow",
        &[
            "In the else branch",
            "reborrow through other",
            "through the temporary",
        ],
        &["self.s"],
    );
}

#[test]
fn reborrowing_a_result_keeps_the_field_and_call() {
    let svg = fixture("return_nested_place");
    // _4 = IndexMut(ps, 0), _3 = &mut ((*_4).0), _2 = &mut *_3.
    // _0 = &mut *_2, then StorageDead(_2) while the region still
    // covers Return. Keep the cut distinct from ending the borrow.
    // These are two serialized marks at one centre. The call at
    // bb0[5] supplies the receiver. The field is taken in bb1, after
    // the call returns. The viewer joins them in that order.
    let doc = Document::parse(&svg).unwrap();
    let mark = |key: &str| {
        let mut nodes = doc.descendants().filter(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with(key))
        });
        let node = nodes.next().unwrap_or_else(|| panic!("missing {key}"));
        assert!(nodes.next().is_none(), "ambiguous {key}");
        assert!(node.has_attribute("data-rv-proofs"));
        node
    };
    let dot = mark("ps@b30_p1@L60:dot");
    let call = mark("ps@b30_p1@L60:call");
    for (centre, origin) in [("cx", "x"), ("cy", "y"), ("data-hash", "data-hash")] {
        assert_eq!(
            dot.attribute(centre).unwrap(),
            call.attribute(origin).unwrap()
        );
    }
    assert_eq!(call.attribute("data-rv-loan"), Some("0"));
    let first = dot
        .attribute("data-rv-proofs")
        .unwrap()
        .split(':')
        .next()
        .unwrap();
    assert_eq!(
        call.attribute("data-rv-before").unwrap(),
        format!("{first} -0")
    );
    assert_eq!(
        call.attribute(replay::TEXT),
        Some("Rust borrows *ps mutably for ps[0].")
    );
    assert_eq!(
        call.attribute(replay::BRIEF),
        Some("Mutable borrow of *ps for ps[0].")
    );
    assert_eq!(dot.attribute(replay::TEXT), Some(concat!(
        "This is the last direct use of the caller’s reference in ps. ",
        "Rust borrows ps[0].x mutably through the indexing result and returns a reborrow. ",
        "Tracking through the indexing result and the final temporary ends before return."
    )));
    assert_eq!(
        dot.attribute(replay::BRIEF),
        Some(concat!(
        "Last direct use of parameter ps. ",
        "Mutable reference to ps[0].x through the indexing result, then a returned reborrow. ",
        "Tracking through the indexing result and the final temporary ends before return."
    ))
    );
    for (key, target) in [
        ("↩@L48:fn:output", "TOTAL"),
        ("↩@L52:fn:output", "GRID[1][0]"),
    ] {
        both(
            &svg,
            key,
            &["mutable reference to", target, "through the temporary"],
            &["borrow ends", "may now use"],
        );
    }
    // No mutable loan is issued for _0 on the immutable return.
    both(
        &svg,
        "rows>caller@L64:arrow",
        &["immutable reborrow"],
        &["tracking", "Tracking"],
    );
}

#[test]
fn an_indexed_result_is_distinct_from_its_returned_reborrow() {
    let svg = fixture("return_elem_reborrow");
    both(
        &svg,
        "g@b6_p0@L19:dot",
        &[
            "Tracking through the temporary ends before return.",
            "mutable reference to g[i][j]",
            "reborrow",
            "reference stays valid",
        ],
        &["borrow of g ends"],
    );
    both(
        &svg,
        "w@b7_p0>caller@L24:arrow",
        &["mutable reference into w"],
        &["through the temporary", "borrow of w ends"],
    );
    // This parameter's exit is the successful Return itself.
    both(
        &svg,
        "w@b7_p0@L25:dot",
        &[
            "goes out of scope",
            "through the temporary",
            "returned mutable reference stays valid",
        ],
        &["borrow of w ends"],
    );
}

#[test]
fn closure_body_return_does_not_claim_the_wrapper_calls_it() {
    // ignore drops its argument and returns None. The closure body
    // still writes its own _0, as do the two branches and the slot case.
    let svg = fixture("known_bugs/1689_kept_field_loans");
    for (key, origin) in [
        ("ignored@L57:dot", "ignored"),
        ("slot@L118:dot", "slot"),
        ("left@L98:dot", "left"),
        ("right@L100:dot", "right"),
    ] {
        both(
            &svg,
            key,
            &[
                &format!("captured {origin}"),
                "The closure returns a mutable reborrow",
                "through the temporary",
            ],
            &["ignore calls", "ignore returns a mutable", "borrow ends"],
        );
    }
    // The second Ref, already described on its own, writes _0.
    for key in ["shared@L66:dot", "shared@L67:dot"] {
        both(
            &svg,
            key,
            &[
                "the captured shared",
                "The closure returns this immutable reborrow",
            ],
            &["Tracking through", "returns a mutable"],
        );
    }
}

#[test]
fn returning_a_capture_or_its_referent_keeps_the_distinction() {
    let svg = fixture("rv3_issues/1691_move_and_named_closure");
    both(
        &svg,
        "p@L6:dot",
        &[
            "value behind the captured p",
            "The closure returns this immutable reference",
        ],
        &["Tracking through", "returns a mutable"],
    );
    both(
        &svg,
        "b@L7:dot",
        &[
            "the captured b",
            "The closure returns this immutable reference",
        ],
        &["value behind", "Tracking through"],
    );
    let svg = fixture("rv3_issues/1701_move_ref_into_closure_arg");
    both(
        &svg,
        "r@L4:dot",
        &[
            "value behind the captured r",
            "The closure returns this mutable reference",
        ],
        &["Tracking through", "returns an immutable"],
    );
}

#[test]
fn slice_result_reborrow_on_the_successful_index_edge() {
    let svg = inline(
        "return_indexed_capture",
        r#"fn run() -> usize {
    let mut backing = String::from("hello world");
    let slice_from = |n: usize| &backing[n..];
    let tail = slice_from(6);
    let len = tail.len();
    backing.push('!');
    len + backing.len()
}
"#,
    );
    both(
        &svg,
        "backing@L3:dot",
        &[
            "temporary immutable reference",
            "The closure returns an immutable reborrow of backing[n..]",
        ],
        &["returns a mutable", "Tracking through"],
    );
}

#[test]
fn a_result_lifetime_does_not_identify_a_referent() {
    // The body returns only x. rustc rejects b.clear() before q.clear()
    // with E0499 and accepts it afterwards, just as it does for a.
    let svg = inline(
        "tie",
        r#"fn tie<'a>(x: &'a mut String, y: &'a mut String) -> &'a mut String {
    x
}
fn f(mut a: String, mut b: String) {
    let q = tie(&mut a, &mut b);
    q.clear();
}
"#,
    );
    for name in ["b", "a"] {
        let key = format!("{name}@L5-6:line");
        both(
            &svg,
            &key,
            &[name, "keeps", "q", "mutably borrowed"],
            &["through q", "points to"],
        );
        let doc = Document::parse(&svg).unwrap();
        let node = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|v| v.starts_with(&key))
            })
            .unwrap();
        assert!(node.attribute(replay::TEXT).unwrap().contains(&format!(
            "The signature keeps {name} mutably borrowed for q. You can’t use {name} directly here."
        )));
        assert!(node
            .attribute(replay::BRIEF)
            .unwrap()
            .contains(&format!("q keeps {name} mutably borrowed. No direct use.")));
    }
    both(
        &svg,
        "q@L5:dot",
        &["a and b", "lifetime", "last direct use"],
        &["points to"],
    );
    // or_insert consumes Entry by value. A reference inside an input
    // type does not give this call a tied reference parameter.
    let entry = fixture("c8_14_hashmap_entry");
    both(
        &entry,
        "map@L7-8:line",
        &["map", "through count"],
        &["count keeps", "Using count"],
    );
}

#[test]
fn a_typed_result_differs_from_the_following_direct_borrow() {
    let svg = inline(
        "typed_result",
        r#"fn pick<'a>(x: &'a mut String, y: &'a mut String) -> &'a mut String {
    y
}
fn f(mut first: String, mut second: String) {
    let answer: &mut String = pick(&mut second, &mut first);
    answer.clear();
    let direct = &mut second;
    direct.clear();
}
"#,
    );

    for name in ["first", "second"] {
        both(
            &svg,
            &format!("{name}@L5-6:line"),
            &["answer keeps", name, "mutabl"],
            &["through answer"],
        );
    }
    both(
        &svg,
        "answer@L5:dot",
        &["second and first", "lifetime"],
        &["points to"],
    );
    both(
        &svg,
        "second@L7-8:line",
        &["through direct"],
        &["answer", "direct keeps"],
    );
}

#[test]
fn separate_normal_exits_keep_their_suppliers() {
    let svg = inline(
        "conditional_reborrow",
        r#"fn get_or_push<'a>(v: &'a mut Vec<String>, key: &str) -> &'a mut String {
    if let Some(pos) = v.iter().position(|s| s == key) {
        return &mut v[pos];
    }
    v.push(String::from(key));
    v.last_mut().unwrap()
}
"#,
    );

    both(
        &svg,
        "v>caller@L3:arrow",
        &[
            "In the Some arm",
            "mutable reference into v",
            "reference to v[pos]",
        ],
        &["unwrap", "matches None", "through the temporary"],
    );
    // The same Some arm has an indexed reborrow on v’s dot. Its
    // anonymous base dies before the shared Return. The other arm
    // instead takes the result of unwrap.
    both(
        &svg,
        "v@L3:dot",
        &[
            "Tracking through the temporary ends before return.",
            "In the Some arm",
            "mutable reference to v[pos]",
            "reborrow",
        ],
        &["unwrap", "matches None"],
    );
    both(
        &svg,
        "unwrap>caller@L6:arrow",
        &[
            "When Rust matches None",
            "unwrap’s result",
            "through the temporary",
        ],
        &["Some arm"],
    );
}

#[test]
fn an_unrelated_earlier_loan_does_not_supply_the_result() {
    let svg = inline(
        "discarded",
        r#"fn observe<'a>(seen: &'a mut String, other: &'a mut String) -> &'a mut String {
    let scratch = &mut *seen;
    scratch.clear();
    other
}
fn mirror<'a>(s: &'a mut String) -> &'a mut String {
    s
}
fn note(comment: &mut String) {
    let tmp = mirror(comment);
    tmp.clear();
}
"#,
    );

    both(
        &svg,
        "other>caller@L4:arrow",
        &["*other", "through the temporary"],
        &["seen", "scratch"],
    );
    both(
        &svg,
        "seen@L3:dot",
        &["of *seen created for scratch ends"],
        &["through the temporary", "caller receives"],
    );
    both(
        &svg,
        "scratch@L2:dot",
        &["mutable reference"],
        &["caller receives", "through the temporary"],
    );
}

#[test]
fn only_the_returned_capture_gets_a_receipt() {
    let svg = inline(
        "earlier_capture",
        r#"fn f() {
    let left = String::from("a");
    let right = String::from("b");
    let pick = || {
        let _ = &left;
        &right
    };
    let _ = pick();
}
"#,
    );

    both(
        &svg,
        "right@L6:dot",
        &[
            "captured right",
            "The closure returns this immutable reference",
        ],
        &["left"],
    );
    both(
        &svg,
        "left@L4:dot",
        &["captures an immutable reference to left"],
        &["closure returns"],
    );
}

#[test]
fn two_paths_inside_the_same_closure() {
    let svg = inline(
        "branch_closure",
        r#"fn run(flag: bool) -> usize {
    let left = String::from("a");
    let right = String::from("b");
    let select = || if flag { &left } else { &right };
    let result = select();
    result.len()
}
"#,
    );

    both(
        &svg,
        "left@L4:dot",
        &[
            "when the captured flag is true",
            "the captured left",
            "The closure returns this immutable reference",
        ],
        &["captured right", "else branch"],
    );
    both(
        &svg,
        "right@L4:dot",
        &[
            "in the else branch",
            "the captured right",
            "The closure returns this immutable reborrow",
        ],
        &["captured left", "flag is true"],
    );
}

#[test]
fn moved_capture_can_supply_a_separate_return_reborrow() {
    // The true arm moves the captured reference directly to _0.
    // In the other arm _3 is moved into, then _0 reborrows *_3.
    let svg = inline(
        "distinct_arms",
        r#"fn choose<'a>(left: &'a mut String, right: &'a mut String, flag: bool) -> &'a mut String {
    let select = move || if flag { left } else { right };
    select()
}
fn caller(mut a: String, mut b: String, test: bool) {
    let answer = choose(&mut a, &mut b, test);
    answer.clear();
}
"#,
    );
    both(
        &svg,
        "right@L2:dot",
        &[
            "The closure returns a mutable reborrow",
            "in the else branch",
            "move from the captured right",
            "through the temporary",
        ],
        &["captured left", "borrow of right ends"],
    );
    both(
        &svg,
        "left@L2:dot",
        &[
            "when the captured flag is true",
            "captured left to the return value",
        ],
        &["captured right", "through the temporary", "reborrow"],
    );
}

#[test]
fn a_mutable_index_can_feed_an_immutable_return() {
    // The final assignments are _0 = &(*_3) for the element and
    // _0 = &(*_2) for the slice. Both start from mutable indexing.
    let svg = inline(
        "index_modes",
        r#"fn mutable(v: &mut Vec<String>, i: usize) -> &mut String {
    &mut v[i]
}
fn read_only(v: &mut Vec<String>, i: usize) -> &String {
    &v[i]
}
fn coerced(v: &mut Vec<String>, i: usize) -> &String {
    &mut v[i]
}
fn indirect(v: &mut Vec<String>, i: usize) -> &String {
    &*(&mut v[i])
}
fn mutable_slice(v: &mut Vec<i32>) -> &mut [i32] {
    &mut v[..]
}
fn coerced_slice(v: &mut Vec<i32>) -> &[i32] {
    &mut v[..]
}
fn only_shared(v: &Vec<String>, i: usize) -> &String {
    &v[i]
}
"#,
    );
    for (arrow, end) in [
        ("v@b5_p2>caller@L8:arrow", "v@b5_p2@L9:dot"),
        ("v@b8_p5>caller@L17:arrow", "v@b8_p5@L18:dot"),
    ] {
        both(
            &svg,
            arrow,
            &["immutable reference into v"],
            &["a mutable reference"],
        );
        both(
            &svg,
            end,
            &[
                "Tracking through the temporary ends before return.",
                "The returned immutable reference stays valid.",
            ],
            &["returned mutable reference"],
        );
    }
    for end in ["v@b3_p0@L3:dot", "v@b7_p4@L15:dot"] {
        both(
            &svg,
            end,
            &["The returned mutable reference stays valid."],
            &["returned immutable reference"],
        );
    }
    // Reading an element through a shared borrow has no corresponding
    // loan kill to explain, even with a mutable input parameter.
    both(
        &svg,
        "v@b4_p1@L6:dot",
        &["goes out of scope"],
        &["through the temporary", "returned mutable reference"],
    );
}

fn two_reborrows(svg: &str, key: &str) {
    both(
        svg,
        key,
        &[
            "temporary mutable reference.",
            "Rust reborrows it. This function returns a second reborrow.",
            "Tracking through both temporaries ends before return.",
        ],
        &["borrow ends", "reference expires", "closure returns"],
    );
}

#[test]
fn returning_the_result_of_a_generic_call() {
    // invoke: _3 = FnOnce::call_once(..) on the normal edge,
    // _2 = &mut *_3, StorageDead(_3), _0 = &mut *_2, StorageDead(_2).
    // Both inferred regions include bb2[0] (Return).
    let svg = fixture("rv3_issues/1701_move_ref_into_closure_arg");
    two_reborrows(&svg, "f@L1:dot:move");
}

#[test]
fn returning_the_result_of_an_impl_trait_call() {
    // keep: the move out of f stays on this dot. The referent
    // survives the two cuts even though f itself has been consumed.
    let svg = fixture("known_bugs/1627_closure_captures_review");
    two_reborrows(&svg, "f@b6_p0@L12:dot:move");
}

#[test]
fn only_the_successful_call_feeding_both_reborrows_gets_the_receipt() {
    let svg = inline(
        "returned_calls",
        r#"fn twice<'a, F, G>(first: F, second: G) -> &'a mut i32
where F: FnOnce() -> &'a mut i32, G: FnOnce() -> &'a mut i32 {
    first();
    second()
}
fn other<'a>(discard: impl FnOnce() -> &'a mut i32, value: &'a mut i32) -> &'a mut i32 {
    let _ = discard();
    value
}
fn frozen<'a>(provide: impl FnOnce() -> &'a mut i32) -> &'a i32 {
    provide()
}
fn indirect<'a>(take: impl FnOnce() -> &'a mut i32) -> &'a mut i32 {
    let result = take();
    result
}
fn branches<'a, F>(test: bool, next: F, alt: &'a mut i32) -> &'a mut i32
where F: FnOnce() -> &'a mut i32 {
    if test { next() } else { alt }
}
"#,
    );
    // Only second supplies the two anonymous reference slots. The
    // other results are discarded, shared, named or merged in _5.
    two_reborrows(&svg, "second@L4:dot:move");
    for key in [
        "first@L3:dot:move",
        "discard@L7:dot:move",
        "provide@L11:dot:move",
        "take@L14:dot:move",
        "next@L19:dot:move",
    ] {
        both(
            &svg,
            key,
            &["moved"],
            &["second reborrow", "through both temporaries"],
        );
    }
}
