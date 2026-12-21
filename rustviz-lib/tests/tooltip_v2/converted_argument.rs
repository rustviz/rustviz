//! Check the conversion and the call separately, at the visible mark.
//! Each expectation follows the typed Unsize and the operand actually
//! moved into the call, including any intervening reborrow.
use super::*;

fn diagram(name: &str) -> String {
    render(tempfile::tempdir().unwrap().path(), name).0
}

fn receipt(svg: &str, mark: &str, pair: &str, reject: &[&str]) {
    // The parsed XML attribute contains the HTML consumed by the viewer.
    let doc = Document::parse(svg).unwrap();
    let mut nodes = doc.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|id| id.starts_with(mark))
            && n.has_attribute(replay::TEXT)
    });
    let node = nodes.next().unwrap_or_else(|| panic!("missing {mark}"));
    assert!(nodes.next().is_none(), "ambiguous {mark}");
    assert!(node.has_attribute("data-rv-proofs"));
    for style in [replay::TEXT, replay::BRIEF] {
        let text = node.attribute(style).unwrap();
        assert_eq!(
            text.matches(&replay::escape(pair)).count(),
            1,
            "{mark} {style} needs {pair} in {text}"
        );
        for bad in reject {
            assert!(
                !text.contains(&replay::escape(bad)),
                "{mark} {style} includes {bad} in {text}"
            );
        }
    }
}

#[test]
fn array_becomes_a_slice_argument() {
    // _3 = move _4 as &[i32], then total(move _3).
    receipt(
        &diagram("slice_ref_value"),
        "a@L26:dot:",
        "&a becomes a temporary immutable slice reference. xs in total receives it.",
        &[
            "temporary mutable slice reference",
            "total receives a reborrow",
        ],
    );
}

#[test]
fn the_constant_argument_does_not_shift_the_mutable_slice() {
    // _3 = move _4 as &mut [i32], set_all(move _3, const 4).
    receipt(
        &diagram("index_assign_through_ref"),
        "a@L18:dot:",
        "&mut a becomes a temporary mutable slice reference. xs in set_all receives it.",
        &["x in set_all", "immutable slice"],
    );
}

#[test]
fn two_conversions_keep_both_the_slot_and_the_call() {
    // shared(move _4, move _7), exclusive(move _11, move _14, ..).
    let svg = diagram("rv3_iterator_item_1972");
    for (line, callee, other) in [(51, "shared", "exclusive"), (52, "exclusive", "shared")] {
        for (array, peer) in [("xs", "ys"), ("ys", "xs")] {
            receipt(
                &svg,
                &format!("{array}@b5_p2@L{line}:dot:"),
                &format!(
                    "&mut {array} becomes a temporary mutable slice reference. {array} in {callee} receives it."
                ),
                &[
                    &format!("&mut {peer}"),
                    &format!("{other} receives"),
                    &format!("{peer} in {callee}"),
                ],
            );
        }
    }
}

#[test]
fn a_trait_object_argument_keeps_the_mutable_reference() {
    // bb2[8] coerces &mut C, bb2[10] moves _4 to twice.
    receipt(
        &diagram("shapes/v13b_f11_dyn_mut_param"),
        "c@b11_p1@L23:dot:",
        "&mut c becomes a temporary mutable trait-object reference. c in twice receives it.",
        &["slice reference", "lifetime-checked", "boxed"],
    );
}

#[test]
fn the_as_cast_precedes_another_reborrow() {
    let svg = diagram("ref_cast_borrow_1175");
    // bb1[14] creates _17 and [17] borrows through it for sum.
    receipt(
        &svg,
        "arr@L8:dot:",
        "Rust converts &arr to a temporary &[i32]. xs in sum receives an immutable reborrow of it.",
        &["lifetime-checked", "sum receives it."],
    );
    // bb13[22] creates a dyn Display reference. [25] reborrows it.
    // [26] has the same erased type. Only _57 reaches show at [28].
    receipt(
        &svg,
        "s@L18:dot:",
        "Rust converts &s to a temporary &dyn Display. d in show receives an immutable reborrow of it.",
        &[
            "new trait object",
            "show receives it.",
            "slice reference",
            "lifetime-checked",
        ],
    );
}

#[test]
fn the_borrow_is_of_the_array_containing_the_copy() {
    // _13 = copy _5, _12 = [move _13, const 2], _11 = &_12.
    // bb3[18] makes the slice. Only _9 goes into slot two of tag.
    receipt(
        &diagram("call_arg_inner_call_1161"),
        "n@L19:dot:",
        "&[n, 2] becomes a temporary immutable slice reference. xs in tag receives it.",
        &["&n becomes", "name in tag", "drop receives it"],
    );
}

#[test]
fn formatting_the_result_does_not_take_the_slice() {
    let svg = diagram("exit_loop_body_all_exit");
    // bb0[14] calls f(move _7). The other result comes from g(0).
    receipt(
        &svg,
        "f>@L34:fn:call",
        "&[1, 0] becomes a temporary immutable slice reference. xs in f receives it.",
        &["g receives", "println! receives"],
    );
    let doc = Document::parse(&svg).unwrap();
    let g = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|v| v.starts_with("g>@L34:fn:call"))
        })
        .unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        assert!(!g.attribute(style).unwrap().contains("slice reference"));
    }
}

#[test]
fn the_function_returning_a_temporary_takes_the_slice() {
    // bb2[12] calls all(move _7). _6 receives the return.
    receipt(
        &diagram("fub3_reserved_end"),
        "all>(temporary_2)@L31:arrow:",
        "&[\"3\"] becomes a temporary immutable slice reference. items in all receives it.",
        &["mutable trait-object"],
    );
}

#[test]
fn a_formatted_result_can_share_the_macro_mark() {
    // bb7[19] calls mixed(move _26), then bb8 borrows _25.
    receipt(
        &diagram("join_after_early_exit"),
        "println!>@L71:fn:call",
        "&[2, 1] becomes a temporary immutable slice reference. v in mixed receives it.",
        &["println! receives it"],
    );
}

#[test]
fn string_references_in_a_promoted_array_stay_in_order() {
    // The promoted array supplies bb0[12] and sum takes _7 at [14].
    receipt(
        &diagram("try_in_loop_two_on_a_line"),
        "sum>@L21:fn:call",
        "&[\"1\", \"2\"] becomes a temporary immutable slice reference. items in sum receives it.",
        &["println! receives", "[\"2\", \"1\"]"],
    );
}

#[test]
fn no_shortcut_from_a_binding_or_across_a_merge() {
    let svg = render_source(
        tempfile::tempdir().unwrap().path(),
        "converted_controls",
        r#"fn pair(a: &[u8], b: &[u8]) { let _ = (a, b); }
fn pass(a: &[u8]) { let _ = a; }
fn contrast(flag: bool) {
    let x = [1u8, 2];
    let y = [3u8, 4];
    pair(&x, &y);
    let saved: &[u8] = &x;
    pass(saved);
    pass(&y[..]);
    pass(if flag { &x } else { &y });
    let _: &[u8] = &y as &[u8];
}
"#,
        false,
    )
    .0;
    // pair takes the two converted values. The calls to pass use
    // a saved reference, a slice already, or the join of two arms.
    let doc = Document::parse(&svg).unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        let texts = doc
            .descendants()
            .filter_map(|n| n.attribute(style))
            .collect::<Vec<_>>();
        for (name, slot) in [("x", "a"), ("y", "b")] {
            let words = format!(
                "&{name} becomes a temporary immutable slice reference. {slot} in pair receives it."
            );
            assert!(
                texts.iter().any(|s| s.contains(&replay::escape(&words))),
                "missing {words}"
            );
        }
        assert!(texts
            .iter()
            .all(|s| !s.contains("pass receives it") && !s.contains("pass receives a reborrow")));
    }
}

#[test]
fn the_declared_parameter_and_call_must_match() {
    // The two calls of take use _3 and _26 from distinct declarations
    // of a. _9 goes into a function pointer, _16 into a closure tuple
    // and later() separates the creation of _20 from the call to with.
    let svg = render_source(
        tempfile::tempdir().unwrap().path(),
        "converted_boundary",
        r#"fn take(a: &[u8]) { let _ = a; }
fn with(a: &[u8], n: usize) { let _ = (a, n); }
fn later() -> usize { 1 }
fn demo() {
    let a = [1u8, 2];
    take(&a);
    let call: fn(&[u8]) = take;
    call(&a);
    let indirect = |_: &[u8]| {};
    indirect(&a);
    with(&a, later());
    let a = [3, 4];
    take(&a);
}
"#,
        false,
    )
    .0;
    let doc = Document::parse(&svg).unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        let mut rows = doc
            .descendants()
            .filter(|node| {
                node.attribute(style)
                    .is_some_and(|s| s.contains("becomes a temporary"))
            })
            .map(|node| {
                let row = node
                    .attribute("data-rv-line")
                    .unwrap()
                    .parse::<u32>()
                    .unwrap();
                let name = if row == 6 { "a" } else { "a₂" };
                let words = format!(
                    "&{name} becomes a temporary immutable slice reference. a in take receives it."
                );
                assert!(
                    node.attribute(style)
                        .unwrap()
                        .contains(&replay::escape(&words))
                );
                row
            })
            .collect::<Vec<_>>();
        rows.sort_unstable();
        assert_eq!(rows, [6, 13]);
    }
}
