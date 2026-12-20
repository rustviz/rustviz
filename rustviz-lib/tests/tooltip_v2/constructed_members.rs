//! Assert the order and the owner on an actual mark in *each* reading.
//! The examples distinguish a move from a copy, a prepared argument from
//! a successful call and a retained destructor from an empty MIR drop.
use super::{render_source, replay, Document};

fn readings(code: &str, fixture: &str) -> Vec<(String, String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), fixture, code, true);
    let doc = Document::parse(&svg).unwrap();
    // XML parsing removes the attribute escape. The viewer consumes
    // one more layer when it displays the tooltip as HTML.
    let text = |s: &str| {
        s.replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    };
    doc.descendants()
        .filter_map(|n| {
            Some((
                n.attribute("data-rv-id")?.into(),
                text(n.attribute(replay::TEXT)?),
                text(n.attribute(replay::BRIEF)?),
            ))
        })
        .collect()
}

fn on_mark<'a>(rows: &'a [(String, String, String)], owner: &str, kind: &str) -> [&'a str; 2] {
    let found = rows
        .iter()
        .filter(|(id, _, _)| id.starts_with(owner) && id.contains(kind))
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{owner} {kind} in {rows:#?}");
    [&found[0].1, &found[0].2]
}

fn ordered(text: &str, parts: &[&str]) {
    let mut after = text;
    for part in parts {
        after = after
            .split_once(part)
            .unwrap_or_else(|| panic!("expected {parts:?} in order, missing {part:?} in {text:?}"))
            .1;
    }
}

fn discarded(rows: &[(String, String, String)], at: &str, make: &str, tag: &str, ty: &str) {
    let [full, brief] = on_mark(rows, "(temporary)@", at);
    ordered(
        full,
        &[
            make,
            "moves into",
            tag,
            ty,
            "Rust drops this temporary here.",
        ],
    );
    ordered(brief, &[make, tag, ty, "This temporary dropped."]);
    for text in [full, brief] {
        assert!(
            !text.contains("to the caller") && !text.contains("drops the String returned by"),
            "{text}"
        );
    }
}

#[test]
fn discarded_some_names_its_payload_before_the_drop() {
    // bb0 make -> _2, bb1 _1 = Some(move _2). Only drop(_1) survives
    // elaboration. A read after Some(s) fails E0382, after Some(&s) it works.
    let rows = readings(
        "fn make() -> String { String::new() }\nfn f() {\n    Some(make());\n}\n",
        "discard_some",
    );
    discarded(&rows, "@L3:dot", "make", "Some", "Option");
}

#[test]
fn discard_is_distinct_from_the_returned_constructor() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/ctor_call_result_783.rs"),
        "ctor_call_result_783",
    );
    discarded(&rows, "@L25:dot", "make", "Some", "Option");
    for text in on_mark(&rows, "make>caller@", "@L17:arrow") {
        assert!(
            text.contains("make") && text.contains("return value"),
            "{text}"
        );
        assert!(!text.contains("temporary Option"), "{text}");
    }
}

#[test]
fn discarded_variant_comes_from_the_adt_not_its_spelling() {
    // Only Envelope::Closed receives give() here. The Option<&String>
    // immediately below neither moves the String nor drops a String.
    let rows=readings(
        "enum Envelope { Open, Closed(String) }\nfn give() -> String { String::new() }\nfn f(s: String) {\n    Envelope::Closed(give());\n    Some(&s);\n    drop(s);\n}\n",
        "discard_custom",
    );
    discarded(&rows, "@L4:dot", "give", "Closed", "Envelope");
    for (id, a, b) in &rows {
        if id.contains("@L5:") {
            for text in [a, b] {
                assert!(
                    !text.contains("moves into Some") && !text.contains("temporary Envelope"),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn empty_repeat_consumes_the_operand_before_the_array_exists() {
    // _3 = move _1; drop(_3) -> bb1; bb1[0] _2 = [].
    // Reading s fails E0382, and let [item] = a fails E0527.
    let rows = readings(
        "fn f(s: String) {\n    let a = [s; 0];\n    drop(a);\n}\n",
        "repeat_zero",
    );
    let [full, brief] = on_mark(&rows, "(temporary)@", "@L2:dot");
    ordered(
        full,
        &[
            "from s",
            "temporary",
            "empty array",
            "Rust drops this temporary here.",
        ],
    );
    ordered(
        brief,
        &[
            "from s",
            "temporary",
            "empty array",
            "This temporary dropped.",
        ],
    );
    for (id, a, b) in &rows {
        if id.contains("@L2:") {
            assert!(!a.contains("a[0]") && !b.contains("a[0]"), "{id} {a} {b}");
        }
    }
    let [a, b] = on_mark(&rows, "s@", "@L2:dot");
    assert!(a.contains("can’t use s") && b.contains("Unusable"));
}

#[test]
fn one_repeat_moves_into_the_only_element() {
    // _3 = move _1; _2 = [move _3; 1]. The nominal drop(_3) is
    // removed. let [item] = a now works, but reading s still fails.
    let rows = readings(
        "fn f(s: String) -> [String; 1] {\n    let a = [s; 1];\n    a\n}\n",
        "repeat_one",
    );
    let [full, brief] = on_mark(&rows, "a@", "@L2:dot");
    ordered(full, &["from s", "a[0]"]);
    ordered(brief, &["from s", "a[0]"]);
    let [a, b] = on_mark(&rows, "s@", "@L2:dot");
    assert!(a.contains("can’t use s") && b.contains("Unusable"));
    assert!(!rows.iter().any(|(id, a, b)| id.contains("@L2:")
        && (a.contains("Rust drops") || b.contains("temporary dropped"))));
}

fn prepared(code: &str, fixture: &str, param: &str, call: &str) {
    // Borrow-check MIR _4 = move _1 dominates Try::branch. The Continue
    // input moves _4, Break drops _4. Reading a in argument 2 fails E0382.
    let rows = readings(code, fixture);
    let [full, brief] = on_mark(&rows, "a@", "@L3:dot");
    assert!(full.contains("can’t use a") && brief.contains("Unusable"));
    for text in [full, brief] {
        assert!(!text.contains("succeeds, move to"), "{text}");
        ordered(
            text,
            &[
                "temporary",
                "before",
                "b?",
                "succeeds",
                &format!("{param} in {call}"),
            ],
        );
    }
    for text in on_mark(&rows, "(temporary)@", "@L3:dot") {
        assert!(
            text.contains("early exit") && text.contains("from a") && text.contains("drop"),
            "{text}"
        );
        assert!(!text.contains("succeeds"), "{text}");
    }
    for text in on_mark(&rows, &format!("{call}>caller@"), "@L3:arrow") {
        ordered(text, &["succeeds", call, "return value"]);
    }
}

#[test]
fn staged_input_to_returned_some_has_two_outcomes() {
    prepared("fn apply(s: String, n: usize) -> String { s }\nfn f(a: String, b: Option<usize>) -> Option<String> {\n    Some(apply(a, b?))\n}\n","custom","s","apply");
}

#[test]
fn staged_input_is_not_the_second_string() {
    prepared("fn cat(a: String, b: String) -> String { a + &b }\nfn f(a: String, b: Option<String>) -> Option<String> {\n    Some(cat(a, b?))\n}\n","earlyarg","a","cat");
}

// Field expressions run in written order. The MIR aggregate uses
// declaration slots, so a positional zip would reverse these values.
const REVERSED: &str = r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
struct Pair { a: Guard, b: Guard }
fn f() {
    let p = Pair { b: Guard(2), a: Guard(1) };
    drop(p.a);
    drop(p.b);
}
"#;
const ARRAYS: &str = r#"enum Trace { Token(&'static str), Quiet }
impl Drop for Trace { fn drop(&mut self) {} }
fn f() {
    let t = [Trace::Token("first"), Trace::Token("second")];
    let x = Some(Trace::Token("inside"));
    drop(t);
    drop(x);
}
"#;
const NESTED: &str = r#"struct D(u8);
impl Drop for D { fn drop(&mut self) {} }
struct Wrap { data: (D, D) }
fn f() {
    let item = Wrap { data: (D(3), D(4)) };
    let pair = ((D(5),), (D(6),));
    drop(item);
    drop(pair);
}
"#;
const VECTORS: &str = r#"fn pairs(rows: Vec<(Option<String>, Option<String>)>) { drop(rows); }
fn f() {
    pairs(vec![(Some(String::from("pear")), None)]);
    let rows = vec![vec![String::from("red")], vec![String::from("blue")]];
    drop(rows);
}
"#;
const ARGUMENTS: &str = r#"struct Tag(u8);
impl Drop for Tag { fn drop(&mut self) {} }
fn take(flag: bool, tags: (Tag, Tag, Tag)) { drop(tags); }
fn f() {
    take(false, (Tag(3), Tag(1), Tag(2)));
    let b = Box::new((Tag(4), Tag(5)));
    drop(b);
}
"#;

fn contains_on(rows: &[(String, String, String)], at: &str, phrase: &str) {
    let here: Vec<_> = rows.iter().filter(|(id, _, _)| id.contains(at)).collect();
    assert!(
        here.iter()
            .any(|r| r.1.contains(phrase) && r.2.contains(phrase)),
        "expected {phrase:?} on the same mark in both styles, got {here:#?}"
    );
}

#[test]
fn field_identity_survives_reversed_evaluation_order() {
    let rows = readings(REVERSED, "constructed_reverse");
    for text in ["Guard(1) moves into p.a", "Guard(2) moves into p.b"] {
        contains_on(&rows, "@L5:", text);
    }
    assert!(rows.iter().all(|(_, a, b)| {
        [a, b].into_iter().all(|x| {
            !x.contains("Guard(1) moves into p.b") && !x.contains("Guard(2) moves into p.a")
        })
    }));
}

#[test]
fn variant_identity_survives_array_and_option_staging() {
    let rows = readings(ARRAYS, "constructed_variants");
    for text in [
        "Trace::Token(\"first\") moves into t[0]",
        "Trace::Token(\"second\") moves into t[1]",
    ] {
        contains_on(&rows, "@L4:", text);
    }
    contains_on(
        &rows,
        "@L5:",
        "Trace::Token(\"inside\") moves into the Some payload of x",
    );
}

#[test]
fn inner_tuple_members_go_to_distinct_fields() {
    let rows = readings(NESTED, "constructed_nested");
    for text in [
        "D(3) moves into item.data.0",
        "D(4) moves into item.data.1",
        "tuple moves into item.data",
    ] {
        contains_on(&rows, "@L5:", text);
    }
    // The outer tuple reads both inner tuples at the same instruction,
    // after both D values have first entered their respective fields.
    for text in on_mark(&rows, "pair@", "@L6:dot") {
        ordered(
            text,
            &[
                "D(5) moves into pair.0.0",
                "D(6) moves into pair.1.0",
                "Their tuples move into pair.0 and pair.1, respectively.",
            ],
        );
    }
}

#[test]
fn string_calls_into_nested_vectors_and_tuple_variants() {
    let rows = readings(VECTORS, "constructed_vectors");
    for text in ["String::from(\"pear\")", "Some", "element 0", "pairs"] {
        contains_on(&rows, "@L3:", text);
    }
    for text in [
        "String::from(\"red\")’s result moves into rows[0][0]",
        "String::from(\"blue\")’s result moves into rows[1][0]",
    ] {
        contains_on(&rows, "@L4:", text);
    }
}

#[test]
fn tuple_members_reach_the_second_argument_and_the_box() {
    let rows = readings(ARGUMENTS, "constructed_arguments");
    // The unit call in this control has no receiving target. A
    // neighboring Box must never claim its tags.
    for text in on_mark(&rows, "Box::new>b@", "@L6:arrow") {
        assert!(
            !["Tag(3)", "Tag(1)", "Tag(2)"]
                .iter()
                .any(|tag| text.contains(tag)),
            "{text}"
        );
    }
    for text in ["Tag(4)", "Tag(5)", "tuple", "Box::new"] {
        contains_on(&rows, "@L6:", text);
    }
}

#[test]
fn a_tuple_in_the_second_slot_reaches_its_own_visible_call() {
    // The same tuple as the unit-call control, now with a returned value.
    let rows = readings(
        r#"struct Tag(u8);
impl Drop for Tag { fn drop(&mut self) {} }
fn take(flag: bool, tags: (Tag, Tag, Tag)) -> usize { drop(tags); flag as usize }
fn f() {
    let total = take(false, (Tag(3), Tag(1), Tag(2)));
    drop(total);
}
"#,
        "numbered",
    );
    for text in on_mark(&rows, "take>total@", "@L5:fn:copy") {
        ordered(
            text,
            &[
                "Tag(3)",
                "Tag(1)",
                "Tag(2)",
                "tuple fields 0, 1 and 2",
                "take",
                "argument 2",
            ],
        );
    }
}

const INITIAL: &str = r#"fn swap(a: &mut Vec<String>, b: &mut Vec<String>) { std::mem::swap(a, b); }
fn f() {
    swap(&mut vec![String::new()], &mut vec![String::new()]);
    vec![String::from("lost")];
}
"#;

const LENGTHENED: &str = r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f() {
    let r = &(Guard(6), Guard(7)).0;
    let v = &vec![Guard(8)];
    let _ = r.0 + v[0].0;
}
"#;

const INTERRUPTION: &str = r#"fn send(v:Vec<String>)->usize { v.len() }
fn f(maybe:Option<String>)->Option<usize> {
    let a = send(vec![String::from("ready")]);
    let b = send(vec![String::from("early"), maybe?]);
    Some(a+b)
}
"#;

const COPY_PAIR: &str = r#"#[derive(Clone,Copy)]
struct Light(u8);
struct Heavy(u8);
impl Drop for Heavy { fn drop(&mut self) {} }
fn f() {
    let pair = (Light(1), Heavy(2));
    drop(pair.1);
    let _ = pair.0;
}
"#;

#[test]
fn mutable_arguments_name_the_initial_vector_not_its_final_contents() {
    // swap exchanges the two vectors. It would be wrong to attribute
    // the eventual destructor of a String to its initial vector here.
    let rows = readings(INITIAL, "constructed_mutable_vectors");
    for n in [1, 2] {
        contains_on(
            &rows,
            "@L3:",
            &format!(
                "Before calling swap, String::new()’s result moved into element 0 of the vector borrowed for argument {n}"
            ),
        );
    }
    // This is the separate discarded vector, irrespective of how the
    // renderer numbers the two earlier mutable argument temporaries.
    let [a, b] = on_mark(&rows, "(temporary", "@L4:dot:temporary_drop");
    for s in [a, b] {
        ordered(
            s,
            &[
                "String::from(\"lost\")",
                "element 0",
                "temporary vector",
                "drop",
            ],
        );
    }
}

#[test]
fn borrowed_tuple_and_vector_members_belong_to_the_temporary() {
    let rows = readings(LENGTHENED, "constructed_lifetime");
    for text in on_mark(&rows, "(temporary", "@L4:dot:acquire") {
        ordered(
            text,
            &["Guard(6) and Guard(7) move into temporary tuple fields 0 and 1, respectively."],
        );
        assert!(
            text.contains("tuple") && text.contains("r") && text.contains("first field"),
            "{text}"
        );
    }
    contains_on(
        &rows,
        "@L5:",
        "Guard(8) moves into element 0 of this temporary vector",
    );
    assert!(rows.iter().all(|(_, a, b)| [a, b]
        .into_iter()
        .all(|x| !x.contains("moves into r.0") && !x.contains("moves into v[0]"))));
}

#[test]
fn a_later_question_can_interrupt_element_construction() {
    let rows = readings(INTERRUPTION, "constructed_interruption");
    contains_on(
        &rows,
        "@L3:",
        "String::from(\"ready\")’s result moves into vector element 0",
    );
    for (id, a, b) in &rows {
        if id.contains("@L4:") {
            for s in [a, b] {
                assert!(
                    !s.contains("String::from(\"early\")’s result moves into vector element 0"),
                    "{id} {s}"
                );
            }
        }
    }
}

#[test]
fn copy_operand_does_not_imply_an_ownership_move() {
    let rows = readings(COPY_PAIR, "constructed_copy");
    contains_on(&rows, "@L6:", "Heavy(2) moves into pair.1");
    for (_, a, b) in &rows {
        for s in [a, b] {
            assert!(
                !s.contains("Light(1) moves") && !s.contains("Heavy(2) moves into pair.0"),
                "{s}"
            );
        }
    }
}

const REPLACEMENTS: &str = r#"enum Item { Label(&'static str) }
impl Drop for Item { fn drop(&mut self) {} }
fn f(mut item: Option<Item>, mut values: Box<[Item; 2]>, take: bool) {
    if take { let [first, _] = *values; drop(first); }
    item = Some(Item::Label("next"));
    *values = [Item::Label("left"), Item::Label("right")];
    drop(item);
    drop(values);
}
"#;

#[test]
fn preparing_a_variant_precedes_replacement_but_array_storage_follows_the_drop() {
    let rows = readings(REPLACEMENTS, "constructed_replacements");
    // A Drop terminator on the old Option follows construction of
    // the RHS. For the array the element moves follow the old drop.
    contains_on(&rows, "@L5:", "Item::Label(\"next\") moved into Some");
    contains_on(&rows, "@L5:", "Option moves to item");
    contains_on(
        &rows,
        "@L6:",
        "Item::Label(\"left\") and Item::Label(\"right\")",
    );
    contains_on(&rows, "@L6:", "elements 0 and 1, respectively");
    for line in ["@L5:", "@L6:"] {
        for style in 0..2 {
            let words = rows
                .iter()
                .filter(|r| r.0.contains(line))
                .map(|r| {
                    if style == 0 {
                        r.1.as_str()
                    } else {
                        r.2.as_str()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            assert!(words.to_lowercase().contains("drop"), "{line} {words}");
        }
    }
}

const BOXED_RECORD: &str = r#"struct Plain { code: u32 }
fn f() {
    let parcel = Box::new(Plain { code: 41 });
    drop(parcel);
}
"#;

#[test]
fn a_plain_record_moves_even_though_its_field_is_copy() {
    // Rustc moves the entire Plain into new. The integer constant is
    // not an independently moved resource.
    let rows = readings(BOXED_RECORD, "constructed_plain");
    for text in on_mark(&rows, "Box::new>parcel@", "@L3:arrow:") {
        ordered(
            text,
            &[
                "Plain { code: 41 } moves as a whole.",
                "Box::new receives Plain { … }.",
                "parcel",
            ],
        );
    }
    // With the transfer on the receipt, leave the name on the label.
    for text in on_mark(&rows, "Box::new>parcel@", "@L3:fn:") {
        assert_eq!(text, "Box::new");
    }
    assert!(rows.iter().all(|(_, a, b)| [a, b]
        .into_iter()
        .all(|s| !s.contains("41 moves") && !s.contains("code moves"))));
}

#[test]
fn vector_members_precede_the_iterator_receipt_on_each_pass() {
    // The array writes use move operands 0 and 1. The vector is
    // consumed by into_iter, and only that result becomes it.
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/for_iterator_continue_outer.rs"),
        "constructed_into_iter",
    );
    for text in on_mark(&rows, "into_iter>it@", "@L19:arrow") {
        ordered(
            text,
            &[
                "On each pass",
                "String::from(\"x\")",
                "String::from(\"y\")",
                "move",
                "elements 0 and 1",
                "respectively",
                "it ",
                "into_iter",
                "vec!",
                "into_iter",
            ],
        );
        assert!(!text.contains("moves into it["), "{text}");
    }
}

#[test]
fn comparison_receives_the_result_after_the_call_takes_the_tuple() {
    // read_pair takes ("old", "right") by value. Its closure can then
    // replace p.0. The comparison borrows the result, not the argument.
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/rv3_closure_review.rs"),
        "constructed_compared",
    );
    for text in on_mark(&rows, "assert_eq!>", "@L98:fn:call") {
        ordered(
            text,
            &[
                "left operand",
                "read_pair receives (\"old\", \"right\") as argument 1.",
                "read_pair",
                "result",
            ],
        );
        assert!(!text.contains("read_pair receives (\"new\""), "{text}");
        assert!(!text.contains("moves"), "{text}");
    }
}

const EMPTY_FIELD: &str = r#"struct Batch { names: Vec<String>, size: usize }
impl Batch { fn show(self) { drop(self); } }
fn f() {
    Batch { names: vec![], size: 0 }.show();
}
"#;

const CLONED: &str = r#"#[derive(Clone)]
struct Word(String);
enum Change { Added(Word) }
fn f(a: Word, b: Word) {
    let events = vec![Change::Added(a), Change::Added(b.clone())];
    drop(events);
    drop(b);
}
"#;

#[test]
fn empty_vector_belongs_to_the_named_field_of_the_receiver() {
    let rows = readings(EMPTY_FIELD, "constructed_empty_field");
    for s in ["empty vector moves into field names", "show", "Batch"] {
        contains_on(&rows, "@L4:", s);
    }
    assert!(rows.iter().all(|(_, a, b)| [a, b]
        .into_iter()
        .all(|s| !s.contains("vector moves into field size") && !s.contains("element 0"))));
}

#[test]
fn the_cloned_payload_moves_without_consuming_the_original() {
    let rows = readings(CLONED, "constructed_cloned_payload");
    for s in [
        "b.clone()’s result moves into the Added payload of events[1]",
        "The Added value moves into events[1]",
    ] {
        contains_on(&rows, "@L5:", s);
    }
    for (id, a, b) in &rows {
        if id.contains("@L5:") {
            for s in [a, b] {
                assert!(
                    !s.contains("b moves into")
                        && !s.contains("b’s resource has moved")
                        && !s.contains(
                            "b.clone()’s result moves into the Added payload of events[0]"
                        ),
                    "{s}"
                );
            }
        }
    }
}

const ZERO_FIELDS: &str = r#"enum Step { Idle, Paused() }
impl Drop for Step { fn drop(&mut self) {} }
fn f() {
    let steps = [Step::Idle, Step::Paused()];
    drop(steps);
}
"#;

#[test]
fn a_tuple_constructor_with_no_arguments_is_still_a_call() {
    let rows = readings(ZERO_FIELDS, "constructed_zero_fields");
    contains_on(&rows, "@L4:", "Step::Idle moves into steps[0]");
    contains_on(&rows, "@L4:", "Step::Paused() moves into steps[1]");
    for (_, a, b) in &rows {
        for s in [a, b] {
            assert!(
                !s.contains("Step::Paused moves") && !s.contains("Step::Idle() moves"),
                "{s}"
            );
        }
    }
}

#[test]
fn a_nested_variant_and_its_sibling_are_distinct() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/identity_cleanup_places.rs"),
        "identity_cleanup_places",
    );
    let owners = rows
        .into_iter()
        .filter(|(id, _, _)| {
            !id.split('@')
                .take_while(|s| !s.starts_with('L'))
                .any(|s| s.contains('.'))
        })
        .collect::<Vec<_>>();
    for text in on_mark(&owners, "pair@", "@L18:dot:acquire") {
        ordered(
            text,
            &[
                r#"Item("payload") moves into Some."#,
                "The Some value moves into pair.0.",
                r#"Item("tail") moves into pair.1."#,
                "pair ",
                "tuple",
            ],
        );
    }
}

#[test]
fn borrowed_fields_keep_the_source_temporary_and_exact_spelling() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/straight_display_windows_1966.rs"),
        "straight_display_windows_1966",
    );
    for (line, n) in [(142, 1), (144, 2)] {
        let at = format!("@L{line}:dot:acquire");
        for text in on_mark(&rows, "(temporary", &at) {
            assert!(
                text.contains(&format!(
                    "Guard(&trace, {n}) moves into temporary tuple field 0."
                )),
                "{text}"
            );
            assert!(
                !text.contains("guard(&trace,") && !text.contains(". the first"),
                "{text}"
            );
            assert!(
                text.contains("first field") && text.contains("immutable"),
                "{text}"
            );
            if n == 1 {
                assert!(text.contains("When flag is true, Guard"), "{text}");
                assert!(
                    text.contains("_guard")
                        && (!text.contains("receives")
                            || text.contains("once the let ends on L145")),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn two_calls_to_box_new_distinguish_inner_from_outer() {
    let rows = readings(
        r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f() {
    let bb = Box::new(Box::new((Guard(7), Guard(3))));
    drop(bb);
}
"#,
        "inner_box",
    );
    for text in on_mark(&rows, "Box::new>bb@", "@L4:fn:") {
        ordered(
            text,
            &[
                "Guard(7)",
                "Guard(3)",
                "tuple fields 0 and 1, respectively.",
                "The tuple moves to the inner Box::new.",
            ],
        );
    }
    for text in on_mark(&rows, "Box::new>bb@", "@L4:arrow:") {
        ordered(
            text,
            &["bb ", "Box::new", "another Box::new result", "Box::new"],
        );
    }
}

#[test]
fn shared_reborrow_of_a_temporary_variant_is_not_a_value_argument() {
    let rows = readings(
        r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
enum Reply { Ok(Guard, usize), Err }
fn measure(r: &Reply) -> usize {
    match r { Reply::Ok(_, n) => *n, Reply::Err => 0 }
}
fn f() {
    let n = measure(&Reply::Ok(Guard(6), 5));
    drop(n);
}
"#,
        "variant_reference",
    );
    for text in on_mark(&rows, "measure>n@", "@L8:arrow:copy") {
        ordered(
            text,
            &[
                "Guard(6) moves into the first field of Ok.",
                "measure receives an immutable reference to that Ok value.",
                "n ",
                "measure",
            ],
        );
        assert!(!text.contains("Ok moves to measure"), "{text}");
    }
}

#[test]
fn a_for_head_consumes_the_vector_at_setup() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        "p4_iterator_review",
    );
    for text in on_mark(&rows, "(temporary", "@L70:dot:acquire") {
        ordered(
            text,
            &[
                r#"Trace("item") and Trace("rest")"#,
                "move into vector elements 0 and 1, respectively.",
                "The vector moves to into_iter.",
                "The loop ",
                "iterator",
            ],
        );
        assert!(!text.contains("On each pass"), "{text}");
    }
}

#[test]
fn a_tuple_enters_the_array_before_the_iterator_call() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/p4_iterator_review.rs"),
        "p4_iterator_review",
    );
    for text in on_mark(&rows, "into_iter>iter@", "@L78:fn:") {
        ordered(
            text,
            &[
                r#"Trace("first") and Trace("second")"#,
                "move into tuple fields 0 and 1, respectively.",
                "The tuple moves into element 0.",
                "The array moves as into_iter’s receiver.",
            ],
        );
    }
    for text in on_mark(&rows, "into_iter>iter@", "@L78:arrow:") {
        ordered(text, &["iter ", "into_iter"]);
    }
}

#[test]
fn capitalization_after_a_path_does_not_change_rust_names() {
    let rows = readings(
        r#"struct Guard(u8);
impl Drop for Guard { fn drop(&mut self) {} }
fn f(ready: bool) {
    if ready {
        let choice = Some(Guard(3));
        drop(choice);
    }
}
"#,
        "conditional_spelling",
    );
    for text in on_mark(&rows, "choice@", "@L5:dot:acquire") {
        ordered(
            text,
            &[
                "When ready is true, Guard(3) moves into the Some payload of choice.",
                "choice ",
                "Some",
            ],
        );
        assert!(!text.contains("guard(3)"), "{text}");
    }
}

#[test]
fn by_value_copy_receiver_keeps_its_components() {
    let rows = readings(
        r#"struct Noncopy { x: u16 }
fn f() {
    let nc = Box::new(Noncopy { x: 3 });
    let cp = Box::new((9, 8));
    drop(nc);
    drop(cp);
}
"#,
        "copy_arguments",
    );
    for text in on_mark(&rows, "Box::new>nc@", "@L3:arrow:") {
        ordered(
            text,
            &[
                "Noncopy { x: 3 } moves as a whole.",
                "Box::new receives Noncopy { … }.",
                "nc ",
            ],
        );
    }
    for text in on_mark(&rows, "Box::new>cp@", "@L4:arrow:") {
        ordered(text, &["Box::new receives (9, 8).", "cp "]);
        assert!(!text.contains("moves"), "{text}");
    }
}

#[test]
fn iterator_adaptor_takes_the_built_range_as_receiver() {
    let rows = readings(
        include_str!("../../../rustviz-plugin/tests/closure_field_capture_through_ref_1093.rs"),
        "closure_field_capture_through_ref_1093",
    );
    for text in on_mark(&rows, "map>it@", "@L42:arrow:move") {
        ordered(
            text,
            &["The range 0..3 moves to map as its receiver.", "it ", "map"],
        );
        assert!(!text.contains("self moves"), "{text}");
    }
}

#[test]
fn a_sentence_in_a_string_is_not_an_ownership_claim() {
    let rows = readings(
        r#"fn take(v: Vec<String>) { drop(v); }
fn f() {
    take(vec![String::from("He goes out of scope. Rust drops k." )]);
}
"#,
        "invalid_string_marker",
    );
    for text in on_mark(&rows, "take>", "@L3:fn:") {
        ordered(
            text,
            &[
                "String::from(…)’s result moves into vector element 0.",
                "vec!",
                "take",
            ],
        );
        assert!(!text.contains("Rust drops k."), "{text}");
    }
}
