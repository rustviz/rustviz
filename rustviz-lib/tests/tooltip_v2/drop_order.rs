//! Compare the text a single mark actually displays in both styles.
//! The order of MIR block numbers (and of the requests for a mark)
//! is not the order in which the retained destructors run.
use super::{render_source, replay, Document};

fn timeline(src: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    render_source(dir.path(), "drop_order", src, false).0
}

fn words(svg: &str, mark: &str) -> [String; 2] {
    let doc = Document::parse(svg).unwrap();
    let mut nodes = doc.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|s| s.starts_with(mark))
            && n.attribute(replay::TEXT).is_some()
    });
    let n = nodes.next().unwrap_or_else(|| panic!("missing {mark}"));
    assert!(nodes.next().is_none(), "ambiguous {mark}");
    [replay::TEXT, replay::BRIEF].map(|key| n.attribute(key).unwrap().to_owned())
}

#[test]
fn retained_field_then_inner_then_outer() {
    // After ElaborateDrops: bb14 drops field 1, bb11 -> bb8 calls
    // Drop on *_7 (the inner Box), bb7 -> bb4 on _1. bb9 and bb5
    // are cleanup. Field 0 went to the caller.
    let svg = timeline("fn f(b: Box<Box<(String,String)>>) -> String {\n    b.0\n}\n");
    assert_eq!(
        words(&svg, "b@L3:dot:"),
        [
            "Rust drops b.1 here. Rust runs the Box destructor for *b here. Rust runs the Box destructor for b here.",
            "b.1 dropped. Box destructor for *b runs. Box destructor for b runs.",
        ]
    );
    for text in words(&svg, "b>caller@L2:arrow:") {
        assert!(
            text.contains("Move from b.0 to the return value."),
            "{text}"
        );
    }
}

#[test]
fn three_boxes_with_two_surviving_fields() {
    // bb21 (.0) -> bb20 -> bb19 (.2) -> bb15 -> bb12 -> bb11
    // -> bb8 -> bb7 -> bb4. Reversing the field list would lose.
    let svg = timeline(
        "fn take_middle(chest: Box<Box<Box<(String, String, String)>>>) -> String {\n    chest.1\n}\n",
    );
    assert_eq!(
        words(&svg, "chest@L3:dot:"),
        [
            "Rust drops chest.0 here. Rust drops chest.2 here. Rust runs the Box destructor for **chest here. Rust runs the Box destructor for *chest here. Rust runs the Box destructor for chest here.",
            "chest.0 dropped. chest.2 dropped. Box destructor for **chest runs. Box destructor for *chest runs. Box destructor for chest runs.",
        ]
    );
}

#[test]
fn both_boxes_without_a_payload_drop() {
    // **chest moves to _0. Both Box::drop calls remain.
    let svg = timeline("fn open(chest: Box<Box<String>>) -> String {\n    **chest\n}\n");
    assert_eq!(
        words(&svg, "chest@L3:dot:"),
        [
            "Rust runs the Box destructor for *chest here. Rust runs the Box destructor for chest here.",
            "Box destructor for *chest runs. Box destructor for chest runs.",
        ]
    );
}

#[test]
fn zero_sized_payload_still_has_a_destructor() {
    // D is zero-sized. bb14, bb8 and bb4 retain all three calls.
    // That does not establish a heap allocation for the pair.
    let svg = timeline(
        "struct D;\nimpl Drop for D { fn drop(&mut self) {} }\nfn f(small: Box<Box<(D, D)>>) -> D {\n    small.0\n}\n",
    );
    assert_eq!(
        words(&svg, "small@L5:dot:"),
        [
            "Rust drops small.1 here. Rust runs the Box destructor for *small here. Rust runs the Box destructor for small here.",
            "small.1 dropped. Box destructor for *small runs. Box destructor for small runs.",
        ]
    );
}

#[test]
fn conditional_payload_precedes_both_box_destructors() {
    // bb24 always drops .0. bb23 can bypass bb22 (.1). Both paths
    // join at bb16, before the two Box destructors in bb13 and bb9.
    let svg = timeline(
        "fn pick(items: Box<Box<(String, String)>>, take: bool) -> Option<String> {\n    if take { Some(items.1) } else { None }\n}\n",
    );
    let [long, short] = words(&svg, "items@L3:dot:");
    for (text, first, last) in [
        (
            long,
            "Rust drops items.0 here. ",
            " Rust runs the Box destructor for *items here. Rust runs the Box destructor for items here.",
        ),
        (
            short,
            "items.0 dropped. ",
            " Box destructor for *items runs. Box destructor for items runs.",
        ),
    ] {
        let conditional = text.strip_prefix(first).and_then(|s| s.strip_suffix(last));
        assert!(
            conditional.is_some_and(|s| s.contains("items.1") && s.contains("flag")),
            "{text}"
        );
    }
}

#[test]
fn one_box_has_the_same_order_on_the_retained_edge() {
    // bb14 skips the payload or goes to bb13. bb13's normal
    // successor is bb10. The other Box call, bb11, is cleanup.
    let svg =
        timeline("fn pick(item: Box<String>, take: bool) {\n    if take { drop(*item) }\n}\n");
    assert_eq!(
        words(&svg, "item@L3:dot:"),
        [
            "Rust checks a drop flag and drops *item only if it still holds a value. Rust runs the Box destructor for item here.",
            "*item dropped if initialized. Box destructor for item runs.",
        ]
    );
}

#[test]
fn early_and_tail_returns_keep_their_own_sibling() {
    // bb1 moves .0 then reaches bb16 (.1) -> bb10 -> bb6.
    // bb2 moves .1 then reaches bb32 (.0) -> bb25 -> bb21.
    let svg = timeline(
        "fn split(boxed: Box<Box<(String, String)>>, quit: bool) -> String {\n    if quit {\n        return boxed.0;\n    }\n    boxed.1\n}\n",
    );
    for (mark, condition, live, moved) in [
        ("boxed@L3:dot:", "true", 1, 0),
        ("boxed@L6:dot:", "false", 0, 1),
    ] {
        let [explain, brief] = words(&svg, mark);
        // On early return bb1 supplies the result from .0 on this
        // same dot, before bb16 destroys .1. The tail dot is separate.
        let (receipt, short_receipt) = if condition == "true" {
            (
                "this provides the value moved from boxed.0 for the return value. ",
                "the value moved from boxed.0 supplies the return value. ",
            )
        } else {
            ("", "")
        };
        assert_eq!(
            explain,
            format!(
                "When quit is {condition}, {receipt}Rust drops boxed.{live} here. Rust runs the Box destructor for *boxed here. Rust runs the Box destructor for boxed here."
            )
        );
        assert_eq!(
            brief,
            format!(
                "When quit is {condition}, {short_receipt}boxed.{live} dropped. Box destructor for *boxed runs. Box destructor for boxed runs."
            )
        );
        assert!(!explain.contains(&format!("drops boxed.{moved}")));
        assert!(!brief.contains(&format!("boxed.{moved} dropped")));
    }
}

#[test]
fn replacement_finishes_the_old_boxes_before_the_store() {
    // bb23 drops .0, bb16 and bb12 destroy the old boxes and only
    // then does bb1 install _4. bb5 drops the new owner separately.
    let svg = timeline(
        "fn reset(mut src: Box<Box<(String, String)>>, other: Box<Box<(String, String)>>) -> String {\n    let out = src.1;\n    src = other;\n    out\n}\n",
    );
    let [long, short] = words(&svg, "src@L3:dot:");
    assert!(long.starts_with("Rust drops the old value in src.0 before replacing it. Rust runs the Box destructor for the old value in *src. Rust runs the Box destructor for the old value in src. src now holds a Box."), "{long}");
    assert!(short.starts_with("Old value in src.0 dropped. Box destructor for the old value in *src runs. Box destructor for the old value in src runs. src holds a Box."), "{short}");
    for text in words(&svg, "src@L5:dot:") {
        assert!(text.contains("dropped") && !text.contains("old"), "{text}");
    }
}

#[test]
fn transferring_the_inner_box_keeps_it_alive() {
    // The inner Box itself moves into _0. Only the outer call remains.
    let svg = timeline("fn unwrap_once(b: Box<Box<String>>) -> Box<String> {\n    *b\n}\n");
    for text in words(&svg, "b@L3:dot:") {
        assert!(
            text.contains("Box destructor for b") && !text.contains("destructor for *b"),
            "{text}"
        );
    }
    let svg = timeline("fn whole(b: Box<Box<String>>) -> Box<Box<String>> {\n    b\n}\n");
    for text in words(&svg, "b@L3:dot:") {
        assert!(
            !text.contains("destructor") && !text.contains("dropped"),
            "{text}"
        );
    }
}

#[test]
fn partial_or_whole_move_keeps_the_payload_guard() {
    // bb27 skips field 0 or reaches bb26. bb21 leads to bb18
    // (Box::drop) on both paths. bb19 is the cleanup alternative.
    let svg = timeline(
        "fn clear(basket: Box<(String, i32)>, yes: bool) {\n    match *basket {\n        (text, 0) => drop(text),\n        all if yes => drop(all),\n        _ => {}\n    }\n}\n",
    );
    assert_eq!(
        words(&svg, "basket@L7:dot:"),
        [
            "Rust checks which parts of *basket still need dropping. Rust runs the Box destructor for basket here.",
            "Only initialized parts of *basket are dropped. Box destructor for basket runs.",
        ]
    );
    for text in words(&svg, "basket.0@L7:dot:") {
        assert!(text.contains("basket.0") && text.contains("if"), "{text}");
    }
}

mod returned {
    use super::*;

    const PAIR: &str = "fn pair(x: &mut (String, String)) -> &mut (String, String) { x }\n";

    #[test]
    fn old_sibling_is_dropped_once_before_the_result_moves_in() {
        // _2 = String::new(), _3 = pair(...), bb2 drops (*_3).1,
        // bb3 stores _2 there. The second store in bb4 is cleanup.
        // The tuple's own destructor is a different event in bb5.
        let svg = timeline(&format!(
            "{PAIR}fn f(mut c: (String, String)) {{\n    pair(&mut c).1 = String::new();\n}}\n"
        ));
        assert_eq!(
            words(&svg, "String::new>@L3:fn:"),
            [
                "Rust drops the old String in the second field reached through pair’s returned reference, then moves String::new’s result there.",
                "Old String dropped in the second field through pair’s returned reference, then String::new’s result moved there.",
            ]
        );
        for text in words(&svg, "c@L4:dot:") {
            assert!(
                text.contains("goes out of scope") && text.contains("dropped"),
                "{text}"
            );
        }
    }

    #[test]
    fn named_field_with_drop_uses_the_actual_type_and_both_calls() {
        // edit returns &mut Key. The old Token in .first, not the
        // sibling or the Key as a whole, has retained drop glue.
        let svg = timeline(
            "struct Token(u32);\nimpl Drop for Token { fn drop(&mut self) {} }\nstruct Key { first: Token, second: Token }\nfn edit(k: &mut Key) -> &mut Key { k }\nfn fresh() -> Token { Token(1) }\nfn replace(k: &mut Key) {\n    edit(k).first = fresh();\n}\n",
        );
        assert_eq!(
            words(&svg, "fresh>@L7:fn:"),
            [
                "Rust drops the old Token in the field named first reached through edit’s returned reference, then moves fresh’s result there.",
                "Old Token dropped in the field named first through edit’s returned reference, then fresh’s result moved there.",
            ]
        );
    }

    #[test]
    fn nested_field_keeps_the_entire_projection() {
        let svg = timeline(
            "struct Item { key: (String, String) }\nfn borrow(x: &mut Item) -> &mut Item { x }\nfn update(x: &mut Item) {\n    borrow(x).key.0 = String::new();\n}\n",
        );
        for text in words(&svg, "String::new>@L4:fn:") {
            assert!(
                text.to_lowercase().contains("old string")
                    && text.contains("field key.0")
                    && text.contains("borrow’s returned reference")
                    && text.contains("String::new’s result"),
                "{text}"
            );
            assert!(
                text.find("drop").unwrap() < text.find("move").unwrap(),
                "{text}"
            );
        }
    }

    #[test]
    fn returned_reference_can_select_either_caller_place() {
        // Do not replace whichever’s result with a guessed alias.
        let svg = timeline(
            "fn whichever<'a>(one: &'a mut (String, String), two: &'a mut (String, String), c: bool)\n    -> &'a mut (String, String) { if c { one } else { two } }\nfn swap(one: &mut (String, String), two: &mut (String, String), c: bool) {\n    whichever(one, two, c).0 = String::new();\n}\n",
        );
        for text in words(&svg, "String::new>@L4:fn:") {
            assert!(
                text.contains("first field")
                    && text.contains("whichever’s returned reference")
                    && !text.contains("one")
                    && !text.contains("two"),
                "{text}"
            );
            assert!(
                text.contains("then") && text.contains("drop") && text.contains("move"),
                "{text}"
            );
        }
    }

    #[test]
    fn one_receipt_per_arm_and_only_its_selected_field() {
        let svg = timeline(&format!(
            "{PAIR}fn f(mut c: (String, String), chosen: bool) {{\n    if chosen {{\n        pair(&mut c).0 = String::new();\n    }} else {{\n        pair(&mut c).1 = String::new();\n    }}\n}}\n"
        ));
        for (mark, cue, field, other) in [
            (
                "String::new>@L4:fn:",
                "When chosen is true, ",
                "first",
                "second",
            ),
            (
                "String::new>@L6:fn:",
                "In the else branch, ",
                "second",
                "first",
            ),
        ] {
            for text in words(&svg, mark) {
                assert!(
                    text.starts_with(cue)
                        && text.contains(&format!("{field} field"))
                        && !text.contains(other)
                        && text.matches("drop").count() == 1
                        && text.matches("move").count() == 1
                        && text.contains("String::new’s result"),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn two_replacements_on_one_line_keep_separate_inputs() {
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String)) {{\n    pair(c).0 = String::from(\"a\"); pair(c).1 = String::new();\n}}\n"
        ));
        for (mark, dest, source, other) in [
            (
                "String::from>@L3:fn:",
                "first field",
                "String::from",
                "String::new",
            ),
            (
                "String::new>@L3:fn:",
                "second field",
                "String::new",
                "String::from",
            ),
        ] {
            for text in words(&svg, mark) {
                assert!(
                    text.contains(dest)
                        && text.contains("drop")
                        && text.contains("move")
                        && text.contains(source)
                        && !text.contains(other),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn direct_referent_is_not_a_field_or_the_reference_itself() {
        let svg = timeline(
            "fn give(x: &mut String) -> &mut String { x }\nfn replace(x: &mut String) {\n    *give(x) = String::new();\n}\n",
        );
        assert_eq!(
            words(&svg, "String::new>@L3:fn:"),
            [
                "Rust drops the old String through give’s returned reference, then moves String::new’s result there.",
                "Old String dropped through give’s returned reference, then String::new’s result moved there.",
            ]
        );
    }

    #[test]
    fn no_old_value_drop_for_copy_move_only_or_manually_drop() {
        for src in [
            "fn pair(x: &mut (String, u32)) -> &mut (String, u32) { x }\nfn number() -> u32 { 7 }\nfn f(c: &mut (String, u32)) {\n    pair(c).1 = number();\n}\n",
            "struct MoveOnly(u8);\nfn pair(x: &mut (String, MoveOnly)) -> &mut (String, MoveOnly) { x }\nfn new() -> MoveOnly { MoveOnly(1) }\nfn f(c: &mut (String, MoveOnly)) {\n    pair(c).1 = new();\n}\n",
            "use std::mem::ManuallyDrop;\nfn pair(x: &mut (String, ManuallyDrop<String>)) -> &mut (String, ManuallyDrop<String>) { x }\nfn f(c: &mut (String, ManuallyDrop<String>)) {\n    pair(c).1 = ManuallyDrop::new(String::new());\n}\n",
        ] {
            let svg = timeline(src);
            let doc = Document::parse(&svg).unwrap();
            for key in [replay::TEXT, replay::BRIEF] {
                let shown = doc
                    .descendants()
                    .filter_map(|n| n.attribute(key))
                    .collect::<Vec<_>>();
                assert!(!shown.is_empty());
                for text in shown {
                    assert!(
                        !text.to_lowercase().contains("old ") && !text.contains("then moves"),
                        "{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn early_exit_destroys_the_rhs_temporary() {
        let svg = timeline(
            "fn fetch(x: &mut (String, String), flag: bool) -> Option<&mut (String, String)> {\n    if flag { Some(x) } else { None }\n}\nfn f(c: &mut (String, String), flag: bool) -> Option<()> {\n    fetch(c, flag)?.1 = String::new();\n    Some(())\n}\n",
        );
        // Break drops the unused RHS, never the old field. Only a
        // separately qualified Continue clause can discuss the field.
        let pair = words(&svg, "(temporary)@L5:dot:");
        for (text, expected) in pair.iter().zip([
            "When ? takes the early exit, Rust drops this temporary here.",
            "When ? takes the early exit, this temporary dropped.",
        ]) {
            let exit = text.split(" When ? succeeds, ").next().unwrap();
            assert_eq!(exit, expected);
            assert!(!exit.contains("old String"), "{text}");
        }
    }

    #[test]
    fn guarded_deep_field_still_fits_in_both_styles() {
        // .inner.pair.1 is Field(0), Field(0), Field(1).
        let svg = timeline(
            "struct Inner { pair: (String, String) }\nstruct Outer { inner: Inner }\nfn select(x: &mut Outer) -> &mut Outer { x }\nfn f(c: &mut Outer, ready: bool) {\n    if ready {\n        select(c).inner.pair.1 = String::new();\n    }\n}\n",
        );
        for text in words(&svg, "String::new>@L6:fn:") {
            assert!(
                text.starts_with("When ready is true, ")
                    && text.contains("field inner.pair.1")
                    && text.contains("drop")
                    && text.contains("select’s returned reference")
                    && text.contains("String::new’s result")
                    && text.contains("move"),
                "{text}"
            );
            assert!(text.split_whitespace().count() <= 25, "{text}");
        }
    }

    #[test]
    fn a_generic_field_may_need_no_drop_glue_after_substitution() {
        let svg = timeline(
            "fn target<T>(x: &mut (T, usize)) -> &mut (T, usize) { x }\nfn f<T: Default>(c: &mut (T, usize)) {\n    target(c).0 = T::default();\n}\n",
        );
        for text in words(&svg, "T::default>@L3:fn:") {
            assert!(
                text.contains("drop")
                    && text.contains("if needed")
                    && text.contains("first field")
                    && text.contains("type T")
                    && text.contains("target’s returned reference")
                    && text.contains("default’s result")
                    && text.contains("move"),
                "{text}"
            );
        }
    }

    #[test]
    fn replacing_a_box_field_names_the_old_box() {
        let svg = timeline(
            "fn pair(x: &mut (String, Box<String>)) -> &mut (String, Box<String>) { x }\nfn f(c: &mut (String, Box<String>)) {\n    pair(c).1 = Box::new(String::new());\n}\n",
        );
        // bb1 first moves _3 into Box::new. The move of _2 into
        // (*_4).1 in bb4 follows the old Box drop in bb3.
        assert_eq!(
            words(&svg, "Box::new>@L3:fn:"),
            [
                "The result of String::new moves to Box::new. Rust drops the old Box in the second field reached through pair’s returned reference, then moves Box::new’s result there.",
                "Move from String::new’s result to Box::new. Old Box dropped in the second field through pair’s returned reference, then Box::new’s result moved there.",
            ]
        );
    }

    #[test]
    fn method_result_with_its_own_drop_dot_does_not_repeat_it() {
        let svg = timeline(
            "struct State((String, String));\nimpl State {\n    fn parts(&mut self) -> &mut (String, String) { &mut self.0 }\n}\nfn f(s: &mut State) {\n    s.parts().0 = String::new();\n}\n",
        );
        for text in words(&svg, "s@L6:dot:") {
            assert!(
                text.contains("s.parts().0") && text.matches("drop").count() == 1,
                "{text}"
            );
        }
        for text in words(&svg, "String::new>@L6:fn:") {
            assert!(
                text.contains("String::new’s result")
                    && text.contains("first field")
                    && !text.contains("drop"),
                "{text}"
            );
        }
    }
}

mod remaining {
    use super::*;

    #[test]
    fn private_field_survives_the_public_move() {
        // bb13 field 1 -> bb10 -> bb7 Box. Field 0 moved to drop.
        let svg = timeline(
            "mod owner {\n    pub struct Bag { pub open: String, kept: String }\n}\nfn take(b: Box<owner::Bag>) {\n    drop(b.open);\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L6:dot:"),
            [
                "Rust drops b.kept. Rust runs the Box destructor for b here.",
                "b.kept dropped. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn private_field_can_precede_the_moved_one() {
        // bb14 field 0 -> bb13 -> bb10 -> bb7 Box. Field 1 moved.
        let svg = timeline(
            "mod owner {\n    pub struct Bag { kept: String, pub open: String }\n}\nfn empty(b: Box<owner::Bag>) {\n    drop(b.open);\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L6:dot:"),
            [
                "Rust drops b.kept. Rust runs the Box destructor for b here.",
                "b.kept dropped. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn private_fields_follow_their_normal_successors() {
        // bb16 field 0 -> bb15 -> bb14 field 2 -> bb10 -> bb7 Box.
        let svg = timeline(
            "mod owner {\n    pub struct Bag { after: String, pub open: String, before: String }\n}\nfn use_one(b: Box<owner::Bag>) {\n    drop(b.open);\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L6:dot:"),
            [
                "Rust drops b.after. Rust drops b.before. Rust runs the Box destructor for b here.",
                "b.after dropped. b.before dropped. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn array_keeps_only_the_middle_element() {
        // bb22 drops [1..2], then bb14 drops the Box.
        let svg = timeline(
            "struct Ticket(String);\nfn unpack(t: Box<[Ticket; 3]>) {\n    let [first, .., last] = *t;\n    drop((first, last));\n}\n",
        );
        assert_eq!(
            words(&svg, "t@L5:dot:"),
            [
                "Rust drops t[1]. Rust runs the Box destructor for t here.",
                "t[1] dropped. Box destructor for t runs.",
            ]
        );
    }

    #[test]
    fn array_keeps_a_half_open_interval() {
        // bb20 drops [1..5] before bb12. The two ends went to _0.
        let svg = timeline(
            "fn halves(packet: Box<[String; 6]>) -> (String, String) {\n    let [first, .., last] = *packet;\n    (first, last)\n}\n",
        );
        assert_eq!(
            words(&svg, "packet@L4:dot:"),
            [
                "Rust drops packet[1..5]. Rust runs the Box destructor for packet here.",
                "packet[1..5] dropped. Box destructor for packet runs.",
            ]
        );
    }

    #[test]
    fn a_separate_column_keeps_its_own_drop() {
        // Field 1 already has a receipt on its own mark.
        let svg = timeline(
            "struct Bag { open: String, kept: String }\nfn take(b: Box<Bag>) {\n    drop(b.open);\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust runs the Box destructor for b here.",
                "Box destructor for b runs.",
            ]
        );
        for s in words(&svg, "b.kept@L4:dot:") {
            assert!(s.contains("b.kept") && s.contains("drop"), "{s}");
        }
    }

    #[test]
    fn both_array_elements_moved_out() {
        // There is only a Box::drop at bb12.
        let svg = timeline(
            "fn take(b: Box<[String; 2]>) -> (String, String) {\n    let [first, last] = *b;\n    (first, last)\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust runs the Box destructor for b here.",
                "Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn a_switched_payload_is_not_an_unconditional_sequence() {
        // bb21 branches according to a flag. Preserve that separate receipt.
        let svg = timeline(
            "mod owner {\n    pub struct Bag { pub open: String, kept: String }\n}\nfn maybe(b: Box<owner::Bag>, yes: bool) {\n    if yes { drop(b.open); }\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L6:dot:"),
            [
                "Rust drops b.kept. Rust runs the Box destructor for b here.",
                "b.kept dropped. Box destructor for b runs.",
            ]
        );
        for s in words(&svg, "b.open@L6:dot:") {
            assert!(s.contains("b.open") && s.contains("if"), "{s}");
        }
    }

    #[test]
    fn private_field_before_a_flag() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { head: String, pub payload: String }\n}\nfn take(p: Box<owned::Packet>, yes: bool) {\n    if yes { drop(p.payload); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L6:dot:"),
            [
                "Rust drops p.head. Rust runs the Box destructor for p here.",
                "p.head dropped. Box destructor for p runs.",
            ]
        );
        assert_eq!(
            words(&svg, "p.payload@L6:dot:"),
            [
                "Rust checks a drop flag and drops p.payload only if it still holds a value.",
                "p.payload dropped if initialized.",
            ]
        );
    }

    #[test]
    fn both_sides_of_a_guard_keep_normal_order() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { head: String, pub payload: String, tail: String }\n}\nfn take(p: Box<owned::Packet>, yes: bool) {\n    if yes { drop(p.payload); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L6:dot:"),
            [
                "Rust drops p.head. Rust drops p.tail. Rust runs the Box destructor for p here.",
                "p.head dropped. p.tail dropped. Box destructor for p runs.",
            ]
        );
        assert_eq!(
            words(&svg, "p.payload@L6:dot:"),
            [
                "Rust checks a drop flag and drops p.payload only if it still holds a value.",
                "p.payload dropped if initialized.",
            ]
        );
    }

    #[test]
    fn separate_flags_share_one_unconditional_field() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { pub a: String, private: String, pub c: String }\n}\nfn take(p: Box<owned::Packet>, first: bool, second: bool) {\n    if first { drop(p.a); }\n    if second { drop(p.c); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L7:dot:"),
            [
                "Rust drops p.private. Rust runs the Box destructor for p here.",
                "p.private dropped. Box destructor for p runs.",
            ]
        );
        assert_eq!(
            words(&svg, "p.a@L7:dot:"),
            [
                "Rust checks a drop flag and drops p.a only if it still holds a value.",
                "p.a dropped if initialized.",
            ]
        );
        assert_eq!(
            words(&svg, "p.c@L7:dot:"),
            [
                "Rust checks a drop flag and drops p.c only if it still holds a value.",
                "p.c dropped if initialized.",
            ]
        );
    }

    #[test]
    fn only_the_field_without_a_column_is_added() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { pub a: String, pub b: String, private: String }\n}\nfn take(p: Box<owned::Packet>, first: bool) {\n    if first { drop(p.a); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L6:dot:"),
            [
                "Rust drops p.private. Rust runs the Box destructor for p here.",
                "p.private dropped. Box destructor for p runs.",
            ]
        );
        assert_eq!(
            words(&svg, "p.a@L6:dot:"),
            [
                "Rust checks a drop flag and drops p.a only if it still holds a value.",
                "p.a dropped if initialized.",
            ]
        );
        assert_eq!(
            words(&svg, "p.b@L6:dot:"),
            ["The value in p.b is dropped here.", "p.b dropped.",]
        );
    }

    #[test]
    fn private_field_with_type_dependent_glue() {
        // The generic MIR has a Drop for T. T can be a type without drop glue.
        let svg = timeline(
            "mod owned {\n    pub struct Packet<T> { pub a: String, private: T }\n}\nfn take<T>(p: Box<owned::Packet<T>>, first: bool) {\n    if first { drop(p.a); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L6:dot:"),
            [
                "Rust runs the Box destructor for p here.",
                "Box destructor for p runs.",
            ]
        );
    }

    #[test]
    fn separate_visible_fields_keep_their_own_receipts() {
        let svg = timeline(
            "struct Packet { a: String, b: String, private: String }\nfn take(p: Box<Packet>, first: bool) {\n    if first { drop(p.a); }\n}\n",
        );
        assert_eq!(
            words(&svg, "p@L4:dot:"),
            [
                "Rust runs the Box destructor for p here.",
                "Box destructor for p runs.",
            ]
        );
        for name in ["b", "private"] {
            let [full, brief] = words(&svg, &format!("p.{name}@L4:dot:"));
            assert!(full.contains(&format!("p.{name}")) && full.contains("dropped"));
            assert_eq!(brief, format!("p.{name} dropped."));
        }
    }

    #[test]
    fn private_field_of_the_old_box_precedes_the_store() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { pub a: String, private: String }\n}\nfn take(mut p: Box<owned::Packet>, first: bool, next: Box<owned::Packet>) {\n    if first { drop(p.a); }\n    p = next;\n    drop(p);\n}\n",
        );
        let [full, brief] = words(&svg, "p@L6:dot:");
        assert!(full.starts_with("Rust drops the old value in p.private. Rust runs the Box destructor for the old value in p."), "{full}");
        assert!(
            brief.starts_with(
                "Old value in p.private dropped. Box destructor for the old value in p runs."
            ),
            "{brief}"
        );
        for style in [full, brief] {
            assert_eq!(style.matches("p.private").count(), 1);
            assert!(style.find("p.private").unwrap() < style.find("next").unwrap());
        }
    }

    #[test]
    fn no_unqualified_extra_field_when_the_owner_is_shadowed() {
        let svg = timeline(
            "mod owned {\n    pub struct Packet { pub a: String, private: String }\n}\nfn take(p: Box<owned::Packet>, first: bool) {\n    if first { drop(p.a); }\n    let p = 7;\n    let _ = p;\n}\n",
        );
        for style in words(&svg, "p@L8:dot:") {
            assert!(style.contains("Box destructor"));
            assert!(!style.contains("p.private"), "{style}");
        }
    }
}

mod projected_write {
    use super::*;

    const PAIR: &str = "fn pair(x: &mut (String, String)) -> &mut (String, String) { x }\n";
    const CREATE: &str = "fn create() -> (String, String) { (String::new(), String::new()) }\n";

    fn assign(line: &str) -> String {
        timeline(&format!(
            "{PAIR}{CREATE}fn f(c: &mut (String, String)) {{\n    {line}\n}}\n"
        ))
    }

    #[test]
    fn a_saved_field_is_stored_after_the_old_value_drops() {
        // bb1 saves (_3.0) in _2. bb2 drops (*_4).1. Only the normal
        // bb3 stores _2 there. In bb13 rustc still drops (_3.1).
        let svg = assign("pair(c).1 = create().0;");
        let [explain, brief] = words(&svg, "(temporary)@L4:dot:");
        assert!(explain.contains("Rust drops the old String in the second field through pair’s returned reference, then stores the value moved from create().0."), "{explain}");
        assert!(brief.contains("Old String dropped in the second field through pair’s returned reference, then the value from create().0 moved there."), "{brief}");
        for text in [explain, brief] {
            let taken = text
                .find("first field of create’s result moved out")
                .unwrap();
            let stored = text.find("pair’s returned reference").unwrap();
            let rest = text.rfind("first field of this temporary").unwrap();
            assert!(taken < stored && stored < rest, "{text}");
            assert_eq!(text.matches("through pair").count(), 1, "{text}");
        }
    }

    #[test]
    fn source_and_destination_ordinals_are_independent() {
        let svg = assign("pair(c).0 = create().1;");
        for text in words(&svg, "(temporary)@L4:dot:") {
            let (before, after) = text.split_once(", then ").unwrap();
            assert!(
                before.contains("first field through pair") && before.contains("drop"),
                "{text}"
            );
            assert!(
                after.contains("create().1") && after.contains("move"),
                "{text}"
            );
        }
    }

    #[test]
    fn named_member_keeps_its_source_name() {
        let svg = timeline(&format!(
            "{PAIR}struct Packet {{ stamp: String, value: String }}\nfn create() -> Packet {{ Packet {{ stamp: String::new(), value: String::new() }} }}\nfn f(c: &mut (String, String)) {{\n    pair(c).1 = create().value;\n}}\n"
        ));
        for text in words(&svg, "(temporary)@L5:dot:") {
            assert!(
                text.contains("second field through pair")
                    && text.contains("drop")
                    && text.contains("create().value"),
                "{text}"
            );
        }
    }

    #[test]
    fn only_the_selected_path_replaces_the_field() {
        let svg = assign("if c.0.is_empty() {\n        pair(c).1 = create().0;\n    }");
        for text in words(&svg, "(temporary)@L5:dot:") {
            assert!(
                text.starts_with("When c.0.is_empty() is true, ")
                    && text.contains("through pair’s returned reference")
                    && text.contains("drop")
                    && text.contains("create().0"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_reassigned_source_cannot_name_the_first_call() {
        let svg = assign(
            "let mut value = create().0;\n    value = String::from(\"new\");\n    pair(c).1 = value;",
        );
        for node in Document::parse(&svg).unwrap().descendants() {
            for key in [replay::TEXT, replay::BRIEF] {
                if let Some(text) = node.attribute(key) {
                    assert!(
                        !(text.contains("pair’s returned reference")
                            && (text.contains("create’s result") || text.contains("create().0"))),
                        "{text}"
                    );
                }
            }
        }
    }
}

mod indirect_write {
    use super::*;

    const FUNCTION: &str = "fn slot(x: &mut (String, String)) -> &mut (String, String) { x }\nfn f(make: fn() -> String, mut a: (String, String)) {\n    slot(&mut a).1 = make();\n}\n";
    const QUESTION: &str = "fn fetch(x: &mut (String, String), flag: bool) -> Option<&mut (String, String)> {\n    if flag { Some(x) } else { None }\n}\nfn f(c: &mut (String, String), flag: bool) -> Option<()> {\n    fetch(c, flag)?.1 = String::new();\n    Some(())\n}\n";

    #[test]
    fn call_through_a_pointer_supplies_the_replacement() {
        // bb0 copies make, then calls it. bb1 calls slot. The old
        // field drops in bb2 before the successful store in bb3.
        for text in words(&timeline(FUNCTION), "make@L3:dot:") {
            let (old, new) = text
                .split_once(", then ")
                .unwrap_or_else(|| panic!("{text}"));
            assert!(
                old.contains("drop")
                    && (old.contains("copies the value in make") || old.contains("Copy from make"))
                    && old.contains("second field")
                    && old.contains("slot’s returned reference"),
                "{text}"
            );
            assert!(new.contains("make") && new.contains("move"), "{text}");
        }
    }

    #[test]
    fn a_different_pointer_keeps_its_name_and_destination() {
        let input = FUNCTION.replace("make", "supply").replace(").1 =", ").0 =");
        for text in words(&timeline(&input), "supply@L3:dot:") {
            assert!(
                text.contains("first field")
                    && text.contains("supply’s result")
                    && !text.contains("second field"),
                "{text}"
            );
        }
    }

    #[test]
    fn the_unused_source_and_old_destination_drop_on_different_legs() {
        // With Some the Continue payload reaches _4, and rustc drops
        // (*_4).1 before the store. Only Break drops the unused _3.
        for text in words(&timeline(QUESTION), "(temporary)@L5:dot:") {
            let clauses: Vec<_> = text.split(". ").collect();
            assert!(
                clauses.iter().any(|s| s.starts_with("When ? succeeds, ")
                    && s.contains("drop")
                    && s.contains("second field")
                    && s.contains("reference in fetch’s result")
                    && s.contains("String::new’s result")),
                "{text}"
            );
            assert!(
                clauses
                    .iter()
                    .any(|s| s.starts_with("When ? takes the early exit, ")
                        && s.contains("temporary")
                        && s.contains("drop")
                        && !s.contains("fetch")),
                "{text}"
            );
        }
    }

    #[test]
    fn ok_supplies_the_reference_not_the_outer_result() {
        let input = QUESTION
            .replace(
                "Option<&mut (String, String)>",
                "Result<&mut (String, String), ()>",
            )
            .replace("Some(x)", "Ok(x)")
            .replace("None", "Err(())")
            .replace("Option<()>", "Result<(), ()>")
            .replace("Some(())", "Ok(())");
        for text in words(&timeline(&input), "(temporary)@L5:dot:") {
            assert!(
                text.contains("When ? succeeds, ")
                    && text.contains("second field")
                    && text.contains("reference in fetch’s result")
                    && !text.contains("fetch’s returned reference"),
                "{text}"
            );
        }
    }

    #[test]
    fn no_old_destructor_for_a_copy_field() {
        let text = timeline(&FUNCTION.replace("String", "i32"));
        for s in words(&text, "make@L3:dot:") {
            assert!(!s.contains("drop"), "{s}");
        }
    }

    #[test]
    fn two_stores_on_one_row_do_not_share_a_receipt() {
        let src = FUNCTION.replace(
            "slot(&mut a).1 = make();",
            "slot(&mut a).1 = make(); slot(&mut a).0 = make();",
        );
        let svg = timeline(&src);
        for key in [replay::TEXT, replay::BRIEF] {
            let doc = Document::parse(&svg).unwrap();
            let text = doc
                .descendants()
                .filter_map(|v| v.attribute(key))
                .collect::<Vec<_>>();
            assert!(text.iter().any(|s| s.contains("make")));
            assert!(text
                .iter()
                .all(|s| !s.contains("slot’s returned reference")));
        }
    }

    #[test]
    fn both_previous_questions_must_succeed_to_reach_the_second_write() {
        let src = QUESTION.replace(
            "    Some(())",
            "    fetch(c, !flag)?.0 = String::new();\n    Some(())",
        );
        for text in words(&timeline(&src), "(temporary_2)@L6:dot:") {
            assert!(
                text.split(". ")
                    .any(|s| s.starts_with("After two ? operations succeed, ")
                        && s.contains("drop")
                        && (s.contains("first field") || s.contains("field .0"))
                        && s.contains("reference in fetch’s result")),
                "{text}"
            );
        }
    }
}

mod indirect_controls {
    use super::*;

    #[test]
    fn a_different_anonymous_call_on_the_same_row_is_not_the_replacement() {
        // In the first case _4 goes to drop and _6 is stored after
        // dropping (*_7).1. In the second, the wild let discards _4.
        for expr in [
            "drop(make()); slot(&mut a).1 = String::new();",
            "slot(&mut a).1 = { let _ = make(); String::new() };",
        ] {
            let src = format!(
                "fn slot(x: &mut (String, String)) -> &mut (String, String) {{ x }}\nfn f(make: fn() -> String, mut a: (String, String)) {{\n    {expr}\n}}\n"
            );
            let svg = timeline(&src);
            for text in words(&svg, "make@L3:dot:") {
                assert!(
                    text.contains("make") && !text.contains("slot’s returned reference"),
                    "{text}"
                );
            }
            for node in Document::parse(&svg).unwrap().descendants() {
                for key in [replay::TEXT, replay::BRIEF] {
                    if let Some(text) = node.attribute(key) {
                        assert!(
                            !text
                                .split(". ")
                                .any(|s| s.contains("slot’s returned reference")
                                    && s.contains("make’s result")),
                            "{text}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_nested_projection_is_not_a_single_field() {
        // A drop and a write at (*_5).1.0 cannot witness a replacement
        // of either (*_5).1 or (*_5).0.
        let svg = timeline(
            "fn slot(x: &mut (String, (String, String))) -> &mut (String, (String, String)) { x }\nfn f(make: fn() -> String, mut a: (String, (String, String))) {\n    slot(&mut a).1.0 = make();\n}\n"
        );
        for text in words(&svg, "make@L3:dot:") {
            assert!(text.contains("make"), "{text}");
            assert!(
                !text.contains("first field") && !text.contains("second field"),
                "{text}"
            );
        }
    }
}

mod moved_input {
    use super::*;

    const PAIR: &str = "fn pair(x: &mut (String, String)) -> &mut (String, String) { x }\n";

    #[test]
    fn the_saved_argument_replaces_only_the_old_sibling() {
        // _3 = move _2 precedes _4 = pair(...). bb1 drops (*_4).1.
        // bb2 stores _3. bb3 is cleanup and does not supply a second write.
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String), next: String) {{\n    pair(c).1 = next;\n}}\n"
        ));
        let [full, brief] = words(&svg, "next@L3:dot:");
        assert!(full.contains("Rust drops the old String in the second field through pair’s returned reference, then stores the value moved from next."), "{full}");
        assert!(brief.contains("Old String dropped in the second field through pair’s returned reference, then the value from next moved there."), "{brief}");
        for key in [replay::TEXT, replay::BRIEF] {
            let doc = Document::parse(&svg).unwrap();
            let count = doc
                .descendants()
                .filter_map(|n| n.attribute(key))
                .map(|s| s.matches("through pair’s returned reference").count())
                .sum::<usize>();
            assert_eq!(count, 1);
        }
    }

    #[test]
    fn the_input_projection_does_not_name_the_old_field() {
        // bb0 stages only next.1. The old first field is dropped in bb1,
        // then replaced in bb2. next.0 has its own drop in bb13.
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String), next: (String, String)) {{\n    pair(c).0 = next.1;\n}}\n"
        ));
        for key in [replay::TEXT, replay::BRIEF] {
            let doc = Document::parse(&svg).unwrap();
            let mut receipts = doc
                .descendants()
                .filter_map(|n| n.attribute(key))
                .filter(|s| s.contains("through pair’s returned reference"));
            let text = receipts.next().expect("no receipt for the old field");
            let (before, after) = text.split_once(", then ").unwrap();
            assert!(
                before.contains("drop") && before.contains("first field through pair"),
                "{text}"
            );
            assert!(
                after.contains("next.1") && after.contains("move") && !after.contains("next.0"),
                "{text}"
            );
            assert!(receipts.next().is_none());
        }
    }

    #[test]
    fn a_returned_reference_does_not_identify_either_argument() {
        let svg = timeline(
            "fn choose<'a>(one: &'a mut (String, String), two: &'a mut (String, String), c: bool) -> &'a mut (String, String) { if c { one } else { two } }\nfn f(c: &mut (String, String), next: String, d: &mut (String, String), yes: bool) {\n    choose(c, d, yes).1 = next;\n}\n",
        );
        for text in words(&svg, "next@L3:dot:") {
            assert!(
                text.contains("second field through choose’s returned reference")
                    && text.contains("drop")
                    && text.contains("move"),
                "{text}"
            );
            assert!(!text.contains("c.1") && !text.contains("d.1"), "{text}");
        }
    }

    #[test]
    fn mutually_exclusive_stores_keep_their_own_field_and_cue() {
        // The same named source supplies _5 or _8. The first normal
        // store is to (*_6).1 in bb3, the other to (*_9).0 in bb8.
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String), next: String, yes: bool) {{\n    if yes {{\n        pair(c).1 = next;\n    }} else {{\n        pair(c).0 = next;\n    }}\n}}\n"
        ));
        for (id, guard, field, other) in [
            ("next@L4:dot:", "When yes is true, ", "second", "first"),
            ("next@L6:dot:", "In the else branch, ", "first", "second"),
        ] {
            for text in words(&svg, id) {
                assert!(
                    text.starts_with(guard)
                        && text
                            .contains(&format!("{field} field through pair’s returned reference"))
                        && !text.contains(&format!("{other} field"))
                        && text.matches("drop").count() == 1
                        && text.contains("next"),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn a_type_parameter_can_be_instantiated_without_drop_glue() {
        // Generic MIR keeps a drop of (*_4).1 before storing _3. For
        // get::<u32> there is no destructor to run at this site.
        let svg = timeline(
            "fn get<T>(x: &mut (i32, T)) -> &mut (i32, T) { x }\nfn f<T>(c: &mut (i32, T), next: T) {\n    get(c).1 = next;\n}\n",
        );
        for text in words(&svg, "next@L3:dot:") {
            assert!(
                text.contains("type T")
                    && text.contains("if needed")
                    && text.contains("second field through get’s returned reference")
                    && text.contains("from next"),
                "{text}"
            );
        }
    }

    #[test]
    fn two_replacements_on_one_dot_are_not_one_unconditional_store() {
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String), next: String, yes: bool) {{\n    if yes {{ pair(c).0 = next; }} else {{ pair(c).1 = next; }}\n}}\n"
        ));
        for text in words(&svg, "next@L3:dot:") {
            assert!(!text.contains("through pair’s returned reference"), "{text}");
        }
    }

    #[test]
    fn the_lhs_can_exit_instead_of_replacing_the_old_field() {
        // The staged input can be destroyed on the early return. Its
        // unconditional move dot cannot carry the later replacement.
        let svg = timeline(&format!(
            "{PAIR}fn f(c: &mut (String, String), next: String, skip: bool) {{\n    pair({{ if skip {{return}} c }}).1 = next;\n}}\n"
        ));
        for text in words(&svg, "next@L3:dot:") {
            assert!(
                !text.contains("through pair’s returned reference"),
                "{text}"
            );
        }
    }

    #[test]
    fn an_erased_drop_cannot_witness_a_replacement() {
        // M is not Copy, but it needs no drop glue. The input moves.
        let svg = timeline(
            "struct M(u8);\nfn pair(x: &mut (M, M)) -> &mut (M, M) { x }\nfn f(c: &mut (M, M), next: M) {\n    pair(c).1 = next;\n}\n",
        );
        for text in words(&svg, "next@L4:dot:") {
            assert!(
                !text.to_lowercase().contains("old ")
                    && !text.contains("through pair’s returned reference"),
                "{text}"
            );
        }
    }
}

mod nested_payload {
    use super::*;

    #[test]
    fn a_hidden_sibling_precedes_the_inner_box() {
        // ElaborateDrops leaves the private second field in bb14, the
        // inner Box in bb8 and the outer Box in bb4. Cleanup is separate.
        let svg = timeline(
            "mod m { pub struct R { pub a: String, b: String } }\nfn f(packet: Box<Box<m::R>>) -> String {\n    packet.a\n}\n",
        );
        assert_eq!(
            words(&svg, "packet@L4:dot:"),
            [
                "Rust drops packet.b. Rust runs the Box destructor for *packet here. Rust runs the Box destructor for packet here.",
                "packet.b dropped. Box destructor for *packet runs. Box destructor for packet runs.",
            ]
        );
    }

    #[test]
    fn the_half_open_remainder_precedes_both_boxes() {
        // Index zero leaves. [1..3] in bb17 runs before both Drop calls.
        let svg = timeline(
            "fn f(b: Box<Box<[String;3]>>) -> String {\n    let [x, _, _] = **b;\n    x\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust drops b[1..3]. Rust runs the Box destructor for *b here. Rust runs the Box destructor for b here.",
                "b[1..3] dropped. Box destructor for *b runs. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn a_single_live_index_inside_three_boxes() {
        let svg = timeline(
            "fn ends(b: Box<Box<Box<[String;3]>>>) -> (String,String) {\n    let [x, _, z] = ***b;\n    (x,z)\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust drops b[1]. Rust runs the Box destructor for **b here. Rust runs the Box destructor for *b here. Rust runs the Box destructor for b here.",
                "b[1] dropped. Box destructor for **b runs. Box destructor for *b runs. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn private_fields_on_either_side_keep_declaration_order() {
        let svg = timeline(
            "mod m { pub struct R { z: String, pub a: String, b: String } }\nfn f(packet: Box<Box<m::R>>) -> String {\n    packet.a\n}\n",
        );
        assert_eq!(
            words(&svg, "packet@L4:dot:"),
            [
                "Rust drops packet.z. Rust drops packet.b. Rust runs the Box destructor for *packet here. Rust runs the Box destructor for packet here.",
                "packet.z dropped. packet.b dropped. Box destructor for *packet runs. Box destructor for packet runs.",
            ]
        );
    }

    #[test]
    fn array_fragments_follow_the_drop_edges_instead_of_index_order() {
        // On the normal edge, the half-open suffix reaches the
        // one-element prefix. The two Box calls follow both drops.
        let svg = timeline(
            "fn f(b: Box<Box<[String;4]>>) -> String {\n    let [_, x, _, _] = **b;\n    x\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust drops b[2..4]. Rust drops b[0]. Rust runs the Box destructor for *b here. Rust runs the Box destructor for b here.",
                "b[2..4] dropped. b[0] dropped. Box destructor for *b runs. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn a_visible_field_stays_before_the_hidden_remainder() {
        // bb0 drops visible, then bb8 drops hidden. The visible
        // field has its own receipt before both Box calls.
        let svg = timeline(
            "mod m { pub struct R { pub a: String, pub visible: String, hidden: String } }\nfn f(b: Box<Box<m::R>>) -> String {\n    b.a\n}\n",
        );
        assert_eq!(
            words(&svg, "b@L4:dot:"),
            [
                "Rust drops b.visible here. Rust drops b.hidden. Rust runs the Box destructor for *b here. Rust runs the Box destructor for b here.",
                "b.visible dropped. b.hidden dropped. Box destructor for *b runs. Box destructor for b runs.",
            ]
        );
    }

    #[test]
    fn a_keyword_field_keeps_its_rust_spelling() {
        let svg = timeline(
            "mod m { pub struct R { pub a: String, r#type: String } }\nfn f(b: Box<Box<m::R>>) -> String {\n    b.a\n}\n",
        );
        for text in words(&svg, "b@L4:dot:") {
            assert!(text.contains("b.r#type") && !text.contains("b.type"), "{text}");
        }
    }

    #[test]
    fn replacing_the_boxes_drops_only_the_old_remainder() {
        // The suffix of the old payload is destroyed before the
        // replacement. The final drop of b has a new, complete value.
        let svg = timeline(
            "mod m { pub struct R { pub a: String, b: String } }\nfn f(mut b: Box<Box<m::R>>, other: Box<Box<m::R>>) -> String {\n    let old = b.a;\n    b = other;\n    old\n}\n",
        );
        let [explain, brief] = words(&svg, "b@L4:dot:");
        assert!(explain.starts_with("Rust drops the old value in b.b. Rust runs the Box destructor for the old value in *b. Rust runs the Box destructor for the old value in b."), "{explain}");
        assert!(brief.starts_with("Old value in b.b dropped. Box destructor for the old value in *b runs. Box destructor for the old value in b runs."), "{brief}");
        for text in words(&svg, "b@L6:dot:") {
            assert!(!text.contains("b.b") && !text.contains("old value"), "{text}");
        }
    }

    #[test]
    fn a_shadowed_owner_cannot_name_a_distinct_payload() {
        let svg = timeline(
            "mod m { pub struct R { pub a: String, b: String } }\nfn f(b: Box<Box<m::R>>, other: Box<Box<m::R>>) -> String {\n    let x = b.a;\n    let b = other;\n    drop(b);\n    x\n}\n",
        );
        for text in words(&svg, "b@L7:dot:") {
            assert!(!text.contains("b.b") && !text.contains("b₂.b"), "{text}");
        }
    }

    #[test]
    fn moving_the_entire_array_leaves_no_index_to_drop() {
        let svg = timeline(
            "fn f(b: Box<Box<[String;2]>>) -> (String,String) {\n    let [x, y] = **b;\n    (x,y)\n}\n",
        );
        for text in words(&svg, "b@L4:dot:") {
            assert!(!text.contains("b[") && !text.contains("drops b."), "{text}");
        }
    }

    #[test]
    fn a_conditional_move_does_not_warrant_an_unconditional_array_drop() {
        let svg = timeline(
            "fn f(b: Box<Box<[String;2]>>, c: bool) -> Option<String> {\n    if c { let [x, _] = **b; Some(x) } else { None }\n}\n",
        );
        for text in words(&svg, "b@L3:dot:") {
            assert!(
                !text.contains("Rust drops b[0].") && !text.contains("b[0] dropped."),
                "{text}"
            );
        }
    }
}
