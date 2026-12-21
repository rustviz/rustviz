//! The move paths and elaborated drops below come from rustc. Keep the
//! exact two-style requirement at the final SVG mark, including joined text.
use super::*;

fn words(svg: &str, mark: &str, full: &str, short: &str) {
    let doc = Document::parse(svg).unwrap();
    let got = doc
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(mark))
        .map(|n| {
            (
                n.attribute(replay::TEXT).unwrap(),
                n.attribute(replay::BRIEF).unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(got, [(full, short)], "{mark}");
}

fn scope(svg: &str, name: &str, line: usize, full: &str, short: &str) {
    words(
        svg,
        &format!("{name}@L{line}:dot:owner_go_out_of_scope"),
        full,
        short,
    );
}

#[test]
fn the_remaining_integer_does_not_run_drop() {
    // _3 = move (_1.0: String). The u32 is still readable. Borrowing p gives E0382.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c4_14_partial_move_field");

    scope(
        &svg,
        "p",
        10,
        "p goes out of scope. Nothing is left to drop: p.name moved to n, and p.age is a u32.",
        "p leaves scope. Nothing dropped.",
    );
}

#[test]
fn struct_update_leaves_exactly_one_field_to_drop() {
    // Update copies active, moves username and leaves the old email. Drop elaboration retains only (_1.2).
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c5_04_struct_update");

    scope(
        &svg,
        "user1",
        18,
        "user1 goes out of scope. user1.username was moved out, so only user1.email is dropped.",
        "user1 goes out of scope. user1.email dropped (user1.username moved out).",
    );

    scope(
        &svg,
        "user1.active",
        18,
        "user1.active goes out of scope with user1.",
        "user1.active leaves scope with user1.",
    );
}

#[test]
fn both_tuple_fields_have_a_destination() {
    // _4 = move (_1.0), then _5 = move (_1.1). All three borrows give E0382 after bb4[6].
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "m_07_tuple_var_destructure_move");

    words(&svg,"pair@L3:dot:move","Both fields moved out: pair.0 to a, pair.1 to b. You can’t use pair or either field after this.","pair.0 and pair.1 moved out. pair and its fields can’t be used.");
}

#[test]
fn the_only_field_of_a_consumed_receiver() {
    // _0 = move (_1.0). self has no second field. A subsequent borrow of self gives E0382.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c5_07_method_self_consume");

    words(
        &svg,
        "self@L7:dot:move",
        "self.name moved out, so you can’t use self after this.",
        "self.name moved out. self can’t be used.",
    );
}

#[test]
fn two_empty_option_outcomes_explain_one_function_exit() {
    // bb3 moves the Some field to x. The other edge executes the L3 return with a fieldless None.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c6_08_let_else");

    scope(
        &svg,
        "s",
        6,
        "Parameter s goes out of scope when the function returns. Nothing is left to drop. \
         If s matches Some(x), its String moved to x. \
         If s was None, it held no String and the function returned at L3.",
        "s goes out of scope on return. Nothing to drop. Some’s String moved to x. \
         On None, the function returned at L3.",
    );
}

#[test]
fn none_is_the_input_variant_and_the_return_value_is_an_integer() {
    // bb0 tests _1. bb1 writes 0_usize to _0 on L4. On the
    // other edge bb3 moves ((_1 as Some).0) into the binding s.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "shapes/cr_p16_let_else");
    scope(
        &svg,
        "o",
        6,
        "Parameter o goes out of scope when the function returns. Nothing is left to drop. \
         If o matches Some(s), its String moved to s. \
         If o was None, it held no String and the function returned at L4.",
        "o goes out of scope on return. Nothing to drop. Some’s String moved to s. \
         On None, the function returned at L4.",
    );
}

#[test]
fn rc_clone_drops_each_handle() {
    // Both drops are retained in elaborated MIR. Rc is the owner type. No count or inner drop is inferred.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c15_05_rc_strong_count");

    scope(
        &svg,
        "a",
        7,
        "a goes out of scope. Its Rc is dropped.",
        "a goes out of scope. Rc dropped.",
    );

    scope(
        &svg,
        "b",
        7,
        "b goes out of scope. Its Rc is dropped.",
        "b goes out of scope. Rc dropped.",
    );
}

#[test]
fn method_clone_drops_each_handle() {
    // Both drops are retained in elaborated MIR. Rc is the owner type. No count or inner drop is inferred.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c15_06_rc_method_clone");

    scope(
        &svg,
        "a",
        7,
        "a goes out of scope. Its Rc is dropped.",
        "a goes out of scope. Rc dropped.",
    );

    scope(
        &svg,
        "b",
        7,
        "b goes out of scope. Its Rc is dropped.",
        "b goes out of scope. Rc dropped.",
    );
}

#[test]
fn rc_holding_a_refcell_still_drops_the_handle() {
    // Both drops are retained in elaborated MIR. Rc is the owner type. No count or inner drop is inferred.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "c15_08_rc_refcell");

    scope(
        &svg,
        "value",
        9,
        "value goes out of scope. Its Rc is dropped.",
        "value goes out of scope. Rc dropped.",
    );

    scope(
        &svg,
        "a",
        9,
        "a goes out of scope. Its Rc is dropped.",
        "a goes out of scope. Rc dropped.",
    );
}

#[test]
fn type_identity_survives_an_alias_and_rejects_namesakes() {
    // Rc and Arc use diagnostic items after substitution. c, d and e have different outer ADTs.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "scope_handle_identity",
        r##"use std::rc::Rc as Shared;
use std::sync::Arc as AlsoShared;
struct Rc(String);
struct Arc(String);
fn main() {
    let a = Shared::new(1);
    let b = AlsoShared::new(1);
    let c = Rc(String::from("local"));
    let d = Arc(String::from("local"));
    let e = Some(Shared::clone(&a));
    println!("{} {} {} {} {:?}", a, b, c.0, d.0, e);
}
"##,
        true,
    );
    for (name, ty) in [("a", "Rc"), ("b", "Arc")] {
        scope(
            &svg,
            name,
            12,
            &format!("{name} goes out of scope. Its {ty} is dropped."),
            &format!("{name} goes out of scope. {ty} dropped."),
        );
    }
    for who in ["c", "d", "e"] {
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["place"]["name"] == who && r["fact"]["kind"] == "Drop")
            .unwrap();
        assert!(!["Rc", "Arc"].iter().any(|name| r["explain"]
            .as_str()
            .unwrap()
            .contains(&format!("Its {name} is dropped."))
            || r["brief"]
                .as_str()
                .unwrap()
                .contains(&format!("{name} dropped."))));
    }
}

#[test]
fn the_integer_sibling_can_be_first_and_mutable_fields_can_be_written() {
    // _3 takes _1.1. Mutable other.0 can be initialized again.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "scope_fields",
        r##"struct Packet {
    code: u32,
    content: String,
}
fn main() {
    let item = Packet { code: 5, content: String::new() };
    let body = item.content;
    let tuple = (String::new(), String::new());
    let (left, right) = tuple;
    let mut other = (String::new(), String::new());
    let (x, y) = other;
    other.0 = String::from("new");
    println!("{} {body} {left} {right} {x} {y} {}", item.code, other.0);
}
"##,
        true,
    );
    scope(&svg,"item",14,"item goes out of scope. Nothing is left to drop: item.content moved to body, and item.code is a u32.","item leaves scope. Nothing dropped.");
    assert!(svg.contains("tuple.0 to left, tuple.1 to right."));
    assert!(
        !svg.contains("other or either field")
            && !svg.contains("other and its fields can’t be used")
    );
    assert!(side["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["fact"]["place"]["name"] == "other"));
}

#[test]
fn an_open_product_with_two_live_fields_cannot_say_only() {
    // The elaborated path drops both remaining String fields.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "scope_partial",
        r##"struct Packet { first: String, second: String, third: String }
fn main() {
    let parts = Packet { first: String::new(), second: String::new(), third: String::new() };
    let item = parts.first;
    let exact = (String::from("x"), String::from("y"));
    let (a, b) = exact;
    println!("{item} {} {} {a} {b}", parts.second, parts.third);
}
"##,
        true,
    );
    assert!(svg.contains("exact.0 to a, exact.1 to b."));
    assert!(!svg.contains("so only parts."));
    assert!(side["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["fact"]["place"]["name"] == "parts"));
}

#[test]
fn moving_and_borrowing_a_some_payload_have_different_exits() {
    // One test moves the payload, the other borrows it and can still read the Option.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "scope_param",
        r##"fn consume(record: Option<String>) -> String {
    let Some(name) = record else {
        return String::new();
    };
    name
}
fn inspect(input: Option<String>) -> usize {
    let Some(ref borrowed) = input else {
        return 0;
    };
    borrowed.len()
}
fn main() {
    let a = consume(Some(String::from("Kay")));
    println!("{}", inspect(Some(a)));
}
"##,
        true,
    );
    assert!(svg.contains("If record matches Some(name), its String moved to name."));
    assert!(svg.contains("If record was None, it held no String and the function returned at L3."));
    assert!(svg.contains("Some’s String moved to name. On None, the function returned at L3."));
    assert!(
        !svg.contains("Some’s String moved to borrowed")
            && !svg.contains("input matches Some(borrowed)")
    );
    assert!(side["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["fact"]["place"]["name"] == "input"));
}

#[test]
fn a_reinitialized_receiver_does_not_inherit_the_immutable_statement() {
    // self.inner may be reassigned in replace, and an old immutable receiver loses the only field in take.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(
        dir.path(),
        "scope_self_mut",
        r##"struct Package { inner: String }
impl Package {
    fn take(self) -> String {
        self.inner
    }
    fn replace(mut self) -> String {
        let old = self.inner;
        self.inner = String::from("new");
        old
    }
}
fn main() {
    let item = Package { inner: String::new() };
    let other = Package { inner: item.take() };
    println!("{}", other.replace());
}
"##,
        true,
    );
    let doc = Document::parse(&svg).unwrap();
    let find = |line: &str| {
        let marks = doc
            .descendants()
            .filter_map(|n| n.attribute("data-rv-id"))
            .filter(|id| id.starts_with("self@") && !id.contains(".") && id.ends_with(line))
            .collect::<Vec<_>>();
        assert_eq!(marks.len(), 1, "{marks:?}");
        marks[0]
    };
    words(
        &svg,
        find("@L4:dot:move"),
        "self.inner moved out, so you can’t use self after this.",
        "self.inner moved out. self can’t be used.",
    );
    let again = find("@L7:dot:move");
    let other = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mark"] == again && r["fact"]["kind"] == "FieldsMoved")
        .unwrap();
    assert!(!other["explain"]
        .as_str()
        .unwrap()
        .contains("you can’t use self after this"));
    assert!(!other["brief"]
        .as_str()
        .unwrap()
        .contains("self can’t be used"));
}
