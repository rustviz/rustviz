//! A live binding, a live loan and the value a reference points to are
//! distinct. Check both styles on the actual mark and compile the edits
//! that distinguish the cases. No example has to run.
use super::{render_source, replay};
use roxmltree::Document;
use std::{fs, process::Command};

#[path = "iterator_holders/crossings.rs"]
mod crossings;

fn probe(source: &str, expected: Option<&str>) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("probe.rs"), source).unwrap();
    let run = Command::new("rustc")
        .current_dir(dir.path())
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "-Awarnings",
            "--emit=metadata",
            "probe.rs",
        ])
        .output()
        .unwrap();
    let errors = String::from_utf8(run.stderr).unwrap();
    match expected {
        None => assert!(run.status.success(), "{source}\n{errors}"),
        Some(code) => assert!(
            !run.status.success() && errors.contains(&format!("error[{code}]")),
            "{source}\nexpected {code}\n{errors}"
        ),
    }
}

fn draw(name: &str, source: &str) -> String {
    let d = tempfile::tempdir().unwrap();
    render_source(d.path(), name, source, false).0
}

// Check each matching line or dot separately. A true statement on a
// neighbouring mark doesn't repair a misleading one on this stroke.
fn both(svg: &str, prefix: &str, at: &str, check: impl Fn(&str) -> bool) {
    let doc = Document::parse(svg).unwrap();
    let mut found = false;
    for n in doc.descendants() {
        let Some(mark) = n.attribute("data-rv-id") else {
            continue;
        };
        if !mark.starts_with(prefix) || !mark.contains(at) {
            continue;
        }
        found = true;
        for attribute in [replay::TEXT, replay::BRIEF] {
            let text = n
                .attribute(attribute)
                .unwrap_or_else(|| panic!("{mark} missing {attribute}"));
            assert!(check(text), "{mark} {attribute} {text}");
        }
    }
    assert!(found, "no {prefix} mark with {at}");
}

// The receiver is outside the Some arm. Both normal alternatives
// belong here, including on the last visit to a while-let header.
fn next_choices(svg: &str, name: &str, line: &str) {
    both(svg, &format!("{name}@"), &format!("{line}:dot:"), |s| {
        (s.contains(&format!("next borrows {name} mutably"))
            && s.contains("until the call returns. next returns Some(item) or None."))
            || (s.contains(&format!("borrow of {name} for next"))
                && s.contains("until return. next returns Some or None."))
    });
}

#[test]
fn next_call_following_a_completed_loop() {
    let source = include_str!("../../../rustviz-plugin/tests/same_name_bindings_1400.rs");
    probe(source, None);
    let svg = draw("returns_on_two_passes", source);
    next_choices(&svg, "it", "L78");
    next_choices(&svg, "it2", "L82");
    both(&svg, "e@", "L82:dot:acquire", |s| {
        s.contains("When it2.next() returns Some after it.next() returned None, ")
            && !s.contains("or None.")
    });
}

#[test]
fn next_call_end_and_new_call_are_separate() {
    let source = include_str!("../../../rustviz-plugin/tests/holder_scrutinee_1447.rs");
    probe(source, None);
    let svg = draw("tested_then_ignored", source);
    for line in ["L11", "L22", "L33"] {
        next_choices(&svg, "it", line);
    }
    next_choices(&svg, "it2", "L65");
    // The result saved as o and the ignored result have no direct test.
    for (name, line) in [("it", "L45"), ("it2", "L68")] {
        both(&svg, &format!("{name}@"), &format!("{line}:dot:"), |s| {
            !s.contains("or None.")
        });
    }
}

#[test]
fn next_call_a_break_checks_both_returns() {
    let source = include_str!("../../../rustviz-plugin/tests/fub3_break_return.rs");
    probe(source, None);
    next_choices(&draw("break_on_none", source), "it", "L22");
}

#[test]
fn next_call_must_be_the_trait_method() {
    let source = r#"struct Spelled;
impl Spelled { fn next(&mut self) -> Option<String> { None } }
fn check(mut real: std::vec::IntoIter<String>, mut other: Spelled) {
    if let Some(a) = real.next() { drop(a); }
    if let Some(b) = other.next() { drop(b); }
    for c in real { drop(c); }
}"#;
    probe(source, None);
    let svg = draw("same_name_both_options", source);
    next_choices(&svg, "real", "L4");
    both(&svg, "other@", "L5:dot:", |s| !s.contains("or None."));
    assert_eq!(svg.matches("next returns Some(item) or None.").count(), 1);
    assert_eq!(svg.matches("next returns Some or None.").count(), 1);
}

#[test]
fn next_call_leaves_future_items_open() {
    // The trait permits a later Some following a None.
    let source = r#"struct Flip(bool);
impl Iterator for Flip {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        self.0 = !self.0;
        self.0.then(String::new)
    }
}
fn check(mut flip: Flip) {
    while let Some(x) = flip.next() { drop(x); }
    if let Some(y) = flip.next() { drop(y); }
}"#;
    probe(source, None);
    let svg = draw("non_fused", source);
    for row in ["L10", "L11"] {
        next_choices(&svg, "flip", row);
        both(&svg, "flip@", &format!("{row}:dot:"), |s| {
            !s.contains("exhausted") && !s.contains("no more items")
        });
    }
}

fn selected_input(svg: &str, source: &str, row: &str, expected: bool) {
    both(
        svg,
        &format!("{source}@"),
        &format!("{row}:call:pass_by_static_reference"),
        |s| {
            let text = s.to_lowercase();
            let step = text.contains("the result of iter moves to the for loop.")
                || text.contains("move from iter’s result to the for loop.");
            (text.contains(&format!("iter borrows {source} immutably."))
                || text.contains(&format!("immutable borrow of {source} for iter.")))
                && step == expected
        },
    );
}

#[test]
fn branch_loop_both_writers_supply_the_same_call() {
    let source = include_str!("../../../rustviz-plugin/tests/p4_iterator_review.rs");
    probe(source, None);
    let svg = draw("iter_alternatives", source);
    selected_input(&svg, "a", "L59", true);
    selected_input(&svg, "b", "L59", true);
    both(&svg, "a@", "L59:call:", |s| {
        s.starts_with("When flag is true, ")
    });
    both(&svg, "b@", "L59:call:", |s| {
        s.starts_with("In the else branch, ")
    });
}

#[test]
fn branch_loop_bypass_a_named_iterator() {
    let source = r#"fn f(flag: bool, left: Vec<u8>, right: Vec<u8>) {
    for item in if flag { left.iter() } else { right.iter() } {
        std::hint::black_box(item);
    }
}"#;
    probe(source, None);
    let svg = draw("selected_loop_input", source);
    for name in ["left", "right"] {
        selected_input(&svg, name, "L2", true);
    }
    // The let first assigns the selected result to a user binding.
    let named = source
        .replace("for item in if", "let it = if")
        .replace("} {\n", "};\n    for item in it {\n");
    probe(&named, None);
    let svg = draw("selected_binding", &named);
    assert!(!svg.contains("The result of iter moves to the for loop."));
    assert!(!svg.contains("Move from iter’s result to the for loop."));
    // Calling another method first changes the iterator reaching the loop.
    let adapted = source.replace("} {\n", "}.rev() {\n");
    probe(&adapted, None);
    let svg = draw("selected_reversed", &adapted);
    assert!(!svg.contains("The result of iter moves to the for loop."));
    assert!(!svg.contains("Move from iter’s result to the for loop."));
}

// The iterator may have a dot even though the expression has no
// user binding. The Vec moves once, before the first next call.
fn vector_head(svg: &str, line: &str) {
    both(svg, "(temporary", &format!("{line}:dot:acquire"), |s| {
        let text = s.to_lowercase();
        (text.contains("rust moves the vec that vec! creates into the for loop.")
            && text.contains("the loop gets its items from this iterator."))
            || (text.contains("move from the vec! result to the for loop.")
                && text.contains("the loop receives its iterator."))
    });
}

#[test]
fn vector_loop_multiple_elements() {
    let source =
        include_str!("../../../rustviz-plugin/tests/known_bugs/1682_mixed_vec_elements.rs");
    probe(source, None);
    vector_head(&draw("vector_steps", source), "L30");
}

#[test]
fn vector_loop_shared_contents() {
    let source = include_str!("../../../rustviz-plugin/tests/literal_holds_refs_1433.rs");
    probe(source, None);
    let svg = draw("vector_refs", source);
    vector_head(&svg, "L17");
    both(&svg, "r@", "L17:dot:acquire", |s| {
        s.contains("immutable reference") && s.contains("cop") && !s.contains("vec! result")
    });
}

#[test]
fn vector_loop_early_return() {
    let source = include_str!("../../../rustviz-plugin/tests/p4_iterator_review.rs");
    probe(source, None);
    // The two individually constructed elements have a stronger
    // route. A second explanation of the Vec would crowd it out.
    let svg = draw("vector_constructed", source);
    both(&svg, "(temporary", "L70:dot:acquire", |s| {
        s.contains("move into vector elements 0 and 1, respectively.")
            && s.contains("The vector moves to into_iter.")
            && (s.contains("The loop gets its items from this iterator.")
                || s.contains("The loop receives its iterator."))
    });
    let one = r#"fn f(flag: bool) {
    for item in vec![String::new()] {
        if flag {
            return;
        }
    }
}"#;
    probe(one, None);
    vector_head(&draw("vector_break", one), "L2");
}

#[test]
fn vector_loop_only_the_direct_result() {
    let source = r#"fn f() {
    for x in vec![String::new()] {
        drop(x);
    }
    for x in vec![String::new()].into_iter() { drop(x); }
    let values = vec![String::new()];
    for x in values { drop(x); }
    for x in &vec![String::new()] { println!("{x}"); }
    use std::vec as values;
    for x in values![String::new()] { drop(x); }
    macro_rules! vec { () => { Vec::<String>::new() } }
    for x in vec![] { drop(x); }
}"#;
    probe(source, None);
    let svg = draw("vector_spelling", source);
    vector_head(&svg, "L2");
    assert_eq!(
        svg.matches("Rust moves the Vec that vec! creates into the for loop.")
            .count(),
        1
    );
    assert_eq!(
        svg.matches("Move from the vec! result to the for loop.")
            .count(),
        1
    );
}

// The item is the value inside Option::Some. Its components can have
// different modes even when all of them are bound by a single pattern.
fn item_read(svg: &str, name: &str, line: &str, mode: &str, path: &str) {
    both(
        svg,
        &format!("{name}@"),
        &format!("{line}:dot:acquire"),
        |s| {
            s.contains(&format!("{mode} from {path} to {name}."))
                && !s.contains(if mode == "Move" {
                    "Copy from "
                } else {
                    "Move from "
                })
        },
    );
}

#[test]
fn item_part_tuple_struct_and_nesting() {
    let src = include_str!("../../../rustviz-plugin/tests/for_destructure_1390.rs");
    probe(src, None);
    let svg = draw("component_patterns", src);
    item_read(
        &svg,
        "s",
        "L10",
        "Move",
        "the first field of the iterator item",
    );
    item_read(
        &svg,
        "k",
        "L10",
        "Copy",
        "the second field of the iterator item",
    );
    item_read(
        &svg,
        "name",
        "L18",
        "Move",
        "field name of the iterator item",
    );
    item_read(&svg, "n", "L18", "Copy", "field n of the iterator item");
    item_read(
        &svg,
        "u",
        "L22",
        "Move",
        "the first field of the first field of the iterator item",
    );
    item_read(
        &svg,
        "w",
        "L22",
        "Copy",
        "the second field of the first field of the iterator item",
    );
    item_read(
        &svg,
        "z",
        "L22",
        "Move",
        "the second field of the iterator item",
    );
    item_read(
        &svg,
        "x",
        "L30",
        "Copy",
        "the first field of the value behind the iterator item",
    );
}

#[test]
fn item_part_copies_a_reference_behind_the_item() {
    let src = include_str!("../../../rustviz-plugin/tests/for_ref_copy_str.rs");
    probe(src, None);
    let svg = draw("reference_parts", src);
    for (name, line) in [("w", "L9"), ("t", "L17")] {
        item_read(
            &svg,
            name,
            line,
            "Copy",
            "the value behind the iterator item",
        );
    }
    item_read(
        &svg,
        "k",
        "L13",
        "Copy",
        "the first field of the value behind the iterator item",
    );
    item_read(
        &svg,
        "n",
        "L13",
        "Copy",
        "the second field of the value behind the iterator item",
    );
    both(&svg, "s@", "L21:dot:acquire", |s| {
        !s.contains("Copy from") && !s.contains("Move from")
    });
}

#[test]
fn item_part_omitted_fields() {
    let src = include_str!("../../../rustviz-plugin/tests/for_pattern_rest_drop_1434.rs");
    probe(src, None);
    let svg = draw("rest_components", src);
    item_read(
        &svg,
        "f",
        "L12",
        "Move",
        "the first field of the iterator item",
    );
    item_read(
        &svg,
        "k",
        "L20",
        "Copy",
        "the second field of the iterator item",
    );
    item_read(
        &svg,
        "name",
        "L24",
        "Move",
        "field name of the iterator item",
    );
}

#[test]
fn item_part_three_distinct_positions() {
    let src = include_str!("../../../rustviz-plugin/tests/one_line_diamond_1306_1308_1309.rs");
    probe(src, None);
    let svg = draw("third_component", src);
    for (name, field) in [("f", "first"), ("g", "second"), ("h", "third")] {
        item_read(
            &svg,
            name,
            "L52",
            "Move",
            &format!("the {field} field of the iterator item"),
        );
    }
}

#[test]
fn item_part_no_destructor_still_moves() {
    let src = r#"struct Ticket(u32);

fn f(items: Vec<(Ticket, u32)>) {
    for (ticket, number) in items {
        drop(ticket);
        drop(number);
        drop(number);
    }
}
"#;
    probe(src, None);
    probe(
        &src.replace("drop(ticket);", "drop(ticket); drop(ticket);"),
        Some("E0382"),
    );
    let svg = draw("move_no_drop", src);
    item_read(
        &svg,
        "ticket",
        "L4",
        "Move",
        "the first field of the iterator item",
    );
    item_read(
        &svg,
        "number",
        "L4",
        "Copy",
        "the second field of the iterator item",
    );
}

#[test]
fn item_part_borrow_has_no_value_transfer() {
    let src = r#"fn f(items: Vec<(String, i32, String)>) {
    for (left, count, ref right) in items {
        println!("{left} {count} {right}");
    }
}
"#;
    let other = r#"fn f(items: Vec<(String, i32)>) {
    for (s, n) in &items {
        println!("{s} {n}");
    }
    println!("{items:?}");
}
"#;
    for sample in [src, other] {
        probe(sample, None);
    }
    let svg = draw("borrow_component", src);
    both(&svg, "right@", "L2:dot:acquire", |s| {
        s.contains("immutable reference") && !s.contains("from the third field")
    });
    let borrowed = draw("borrowed_tuple", other);
    for name in ["s@", "n@"] {
        both(&borrowed, name, "L2:dot:acquire", |s| {
            !s.contains("Copy from") && !s.contains("Move from")
        });
    }
    item_read(
        &svg,
        "left",
        "L2",
        "Move",
        "the first field of the iterator item",
    );
    item_read(
        &svg,
        "count",
        "L2",
        "Copy",
        "the second field of the iterator item",
    );
}

#[test]
fn item_part_preserves_pass_and_explicit_next() {
    let control = r#"fn f(mut pairs: impl Iterator<Item = (String, i32)>) {
    while let Some((s, n)) = pairs.next() {
        println!("{s} {n}");
    }
    let (s, n) = (String::new(), 7);
    println!("{s} {n}");
}
"#;
    let src = r#"fn f(items: Vec<(String, bool)>, enabled: bool) {
    if enabled {
        for (s, stop) in items {
            if stop { break; }
            drop(s);
        }
    }
}
"#;
    for sample in [control, src] {
        probe(sample, None);
    }
    let plain = draw("outside_for", control);
    for name in ["s@", "n@"] {
        both(&plain, name, "L2:dot:acquire", |s| {
            !s.contains("iterator item")
        });
        both(&plain, name, "L5:dot:acquire", |s| {
            !s.contains("iterator item")
        });
    }
    let svg = draw("guarded_item", src);
    both(&svg, "s@", "L3:dot:acquire", |s| {
        s.starts_with("On each pass, ")
            && s.contains("Move from the first field of the iterator item to s.")
    });
    item_read(
        &svg,
        "stop",
        "L3",
        "Copy",
        "the second field of the iterator item",
    );
}

// The input of the implicit IntoIterator call is a separate move
// through a compiler temporary. The source dot may be its only mark.
fn moved_to_loop(text: &str, name: &str) -> bool {
    text.contains(&format!(
        "{name}’s value has moved into the for loop. You can’t use {name}"
    )) || text.contains(&format!("{name} moved into the for loop. Unusable"))
}

#[test]
fn for_operand_named_iterators() {
    let src = include_str!("../../../rustviz-plugin/tests/for_over_iterator_var.rs");
    probe(src, None);
    let svg = draw("for_iterators", src);
    // The owned vector's arrow already names the loop.
    both(&svg, "w>", "L13:arrow:move", |s| {
        s.contains("to the for loop.")
    });
    both(&svg, "w@", "L13:dot:move", |s| {
        !s.contains("to the for loop")
    });
    for (binding, line) in [("it", "L4:dot:move"), ("it2", "L10:dot:move")] {
        both(&svg, &format!("{binding}@"), line, |s| {
            moved_to_loop(s, binding) && s.contains("Copy")
        });
    }
}

#[test]
fn for_operand_reference_is_consumed_unlike_a_reborrow() {
    let moved = r#"fn f(xs: &mut Vec<i32>) {
    for y in xs { *y += 1; }
    xs.push(2);
}
"#;
    let again = r#"fn f(xs: &mut Vec<i32>) {
    for y in &mut *xs { *y += 1; }
    xs.push(2);
}
"#;
    probe(moved, Some("E0382"));
    probe(again, None);
    let svg = draw("for_reborrow", again);
    both(&svg, "xs@", "L2:dot:", |s| {
        !s.contains("moved") && s.contains("*xs")
    });
    let src = include_str!("../../../rustviz-plugin/tests/for_head_moved_1129_1164.rs");
    probe(src, None);
    let svg = draw("for_mut_refs", src);
    for (name, at) in [
        ("r1", "L13:"),
        ("r2", "L19:"),
        ("r3", "L26:"),
        ("row", "L27:"),
    ] {
        both(&svg, &format!("{name}@"), &format!("{at}dot:move"), |s| {
            moved_to_loop(s, name)
                && s.to_lowercase().contains("last direct use")
                && (name != "row" || s.starts_with("On each pass, "))
        });
    }
}

#[test]
fn for_operand_mutable_iterator_binding() {
    let moved = r#"fn f(xs: &[i32]) {
    let mut it = xs.iter();
    for y in it { println!("{y}"); }
    let _ = it.next();
}
"#;
    let again = r#"fn f(xs: &[i32]) {
    let mut it = xs.iter();
    for y in &mut it { println!("{y}"); }
    let _ = it.next();
}
"#;
    let reassign = r#"fn f(xs: &[i32], other: &[i32], run: bool) {
    let mut it = xs.iter();
    if run {
        for x in it { println!("{x}"); }
        it = other.iter();
    }
    println!("{:?}", it.next());
}
"#;
    probe(moved, Some("E0382"));
    probe(again, None);
    probe(reassign, None);
    let svg = draw("for_iter_ref", again);
    both(&svg, "it@", "L3:dot:", |s| {
        s.contains("mutable") && !s.contains("moved")
    });
    let svg = draw("for_iter_reassign", reassign);
    both(&svg, "it@", "L4:dot:move", |s| {
        s.starts_with("When run is true, ")
            && (moved_to_loop(s, "it")
                || s.contains("it moves into the for loop. You can’t use it until reassigned."))
            && s.contains(" until ")
    });
}

#[test]
fn for_operand_explicit_call_and_previous_loop() {
    let explicit = r#"fn f(xs: &[i32]) {
    let it = xs.iter();
    let mut consumer = it.into_iter();
    let _ = consumer.next();
}
"#;
    let nested = r#"fn f(xs: &[i32]) {
    let it = xs.iter();
    for y in it.into_iter() { println!("{y}"); }
}
"#;
    for src in [explicit, nested] {
        probe(src, None);
        let svg = draw("for_explicit", src);
        both(&svg, "it@", "L3:dot:move", |s| {
            s.contains("into into_iter.") && !s.contains("the for loop")
        });
    }
    let src = include_str!("../../../rustviz-plugin/tests/for_iterator_drop.rs");
    probe(src, None);
    let svg = draw("for_previous_loop", src);
    both(&svg, "it3@", "L9:dot:move", |s| !s.contains("the for loop"));
    both(&svg, "it3>", "L9:arrow:move", |s| {
        s.contains("to the for loop.")
    });
    both(&svg, "it@", "L21:dot:move", |s| {
        s.starts_with("When the loop on L17 runs out of items, ") && moved_to_loop(s, "it")
    });
}

#[test]
fn for_operand_mutable_reference_to_an_iterator() {
    let copy = r#"fn f(xs: &[i32]) {
    for y in xs { println!("{y}"); }
    println!("{:?}", xs.len());
}
"#;
    probe(copy, None);
    let svg = draw("for_copy", copy);
    both(&svg, "xs@", "L2:dot:duplicate", |s| {
        !s.contains("moved") && s.to_lowercase().contains("cop")
    });
    let src = include_str!("../../../rustviz-plugin/tests/rv3_v2_iterator_contents.rs");
    probe(src, None);
    let svg = draw("for_iter_parameter", src);
    both(&svg, "iterator@", "L42:dot:move", |s| {
        moved_to_loop(s, "iterator") && s.to_lowercase().contains("last direct use")
    });
}

#[test]
fn for_operand_zip_of_two_field_borrows() {
    let src = include_str!("../../../rustviz-plugin/tests/two_field_borrow_through_ref_1080.rs");
    probe(src, None);
    let svg = draw("for_two_fields", src);
    both(&svg, "pairs@", "L68:dot:move", |s| {
        moved_to_loop(s, "pairs") && s.contains("Copy")
    });
}

// A loop can be a prerequisite in MIR without being a second
// condition on a later match. Preserve that match in both styles.
fn later_variant(words: &str, variant: &str) -> bool {
    (words.starts_with(&format!("When Rust matches {variant}, "))
        || words.starts_with(&format!("In the {variant} arm, ")))
        && !words.contains("iteration ends")
        && !words.contains("the iterator ends")
}

#[test]
fn continuation_match_after_mutable_iteration() {
    // s08_vec. The for tests the result of next. On its None edge
    // a fresh get call supplies both branches of the later match.
    let src = r#"fn main() {
    let mut v = vec![1, 2, 3, 4, 5];
    let third = &v[2];
    println!("{third}");
    v.push(6);
    let first = v[0];
    v.push(7);
    println!("{first}");
    for i in &mut v {
        *i += 50;
    }
    match v.get(2) {
        Some(x) => println!("{x}"),
        None => println!("none"),
    }
    let mut names = Vec::new();
    let s = String::from("bob");
    names.push(s);
    let first_name = &names[0];
    println!("{first_name}");
}
"#;
    probe(src, None);
    let svg = draw("get_after_for", src);
    for (mark, at) in [
        ("get>x@", "L13:arrow:"),
        ("x@", "L13:dot:"),
        ("x@", "L13:call:"),
        ("x>v@", "L13:arrow:"),
        ("v@", "L13:dot:"),
    ] {
        both(&svg, mark, at, |s| later_variant(s, "Some"));
    }
    both(&svg, "v@", "L14:dot:", |s| later_variant(s, "None"));
    both(&svg, "v@", "L11:dot:", |s| {
        s.contains("mutable borrow of v ends")
    });
}

#[test]
fn continuation_if_let_after_enumerate() {
    // u09_iter_mut_enum. The iterator borrows scores, whereas the
    // later first_mut and both of its possible ends concern names.
    let src = r#"fn main() {
    let mut scores = vec![10, 20, 30];
    for (i, s) in scores.iter_mut().enumerate() {
        *s += i as i32;
    }
    let mut names = vec![String::from("x")];
    if let Some(first) = names.first_mut() {
        first.push('!');
    }
    let last = names.pop();
    println!("{:?} {:?} {:?}", scores, names, last);
}
"#;
    probe(src, None);
    let svg = draw("first_after_for", src);
    for (mark, at) in [
        ("first_mut>first@", "L7:arrow:"),
        ("first@", "L7:dot:"),
        ("first@", "L8:dot:"),
        ("first@", "L8:call:"),
        ("first>names@", "L8:arrow:"),
        ("names@", "L8:dot:"),
        ("first@", "L9:dot:"),
    ] {
        both(&svg, mark, at, |s| later_variant(s, "Some"));
    }
    both(&svg, "names@", "L9:dot:mutable_reacquire", |s| {
        later_variant(s, "None")
    });
}

#[test]
fn continuation_new_value_after_while_let() {
    // s18_shadow_loop. The only normal exit of the pop loop reaches
    // the initializer. The next loop has its own, unrelated break.
    let src = r#"fn main() {
    let spaces = "   ";
    let spaces = spaces.len();
    let mut stack = vec![String::from("a"), String::from("b")];
    while let Some(top) = stack.pop() {
        println!("{top}");
    }
    let mut counter = 0;
    let result = loop {
        counter += 1;
        if counter == 10 {
            break counter * 2;
        }
    };
    println!("{spaces} {result}");
}
"#;
    probe(src, None);
    let svg = draw("counter_after_pop", src);
    both(&svg, "counter@", "L8:dot:", |s| {
        matches!(s, "counter now holds an i32." | "counter holds an i32.")
    });
}

#[test]
fn continuation_preserves_return_before_exhaustion() {
    // These returns bypass the later match or the assignment, so
    // their qualifiers must retain the actual route out of the loop.
    let early = r#"fn f(v: Vec<String>, later: Option<String>) {
    for word in v {
        if word.is_empty() { return; }
    }
    if let Some(name) = later {
        drop(name);
    }
}
"#;
    let pop = r#"fn f(mut v: Vec<String>) {
    while let Some(x) = v.pop() {
        if x.is_empty() { return; }
    }
    let n = 1;
    drop(n);
}
"#;
    let same_line = r#"fn f(values: Vec<i32>, later: Option<String>) {
    for n in values { drop(n); } if let Some(s) = later { drop(s); }
}
"#;
    for src in [early, pop, same_line] {
        probe(src, None);
    }
    // Sharing a source line does not merge the two discriminants.
    let svg = draw("same_line_match", same_line);
    both(&svg, "later>s@", "L2:arrow:", |s| later_variant(s, "Some"));
    both(&svg, "s@", "L2:dot:", |s| later_variant(s, "Some"));
    let svg = draw("return_in_for", early);
    both(&svg, "name@", "L5:dot:", |s| {
        s.starts_with("When iteration ends and Rust matches Some, ")
    });
    let svg = draw("return_in_while", pop);
    both(&svg, "n@", "L5:dot:", |s| {
        s.starts_with("After the loop ends on None, ")
    });
}

#[test]
fn continuation_retains_both_later_tests() {
    let src = r#"fn f(mut v: Vec<i32>, flag: bool, opt: Option<String>) {
    for x in &mut v { *x += 1; }
    if flag {
        if let Some(s) = opt { drop(s); }
    }
}
"#;
    probe(src, None);
    let svg = draw("two_tests", src);
    for (name, mark) in [
        ("opt>s@", "L4:arrow:"),
        ("s@", "L4:dot:"),
        ("opt@", "L4:dot:"),
    ] {
        both(&svg, name, mark, |s| {
            s.starts_with("When flag is true and Rust matches Some, ")
                && !s.contains("On this path")
        });
    }
}

#[test]
fn continuation_use_of_fresh_local() {
    let src = r#"fn f(mut input: Vec<i32>) {
    while let Some(value) = input.pop() {
        let _ = value;
    }
    let count = 5;
    drop(count);
}
"#;
    probe(src, None);
    let svg = draw("fresh_after_while", src);
    both(&svg, "count@", "L5:dot:", |s| {
        matches!(s, "count now holds an i32." | "count holds an i32.")
    });
    for (mark, at) in [("count@", "L6:dot:"), ("count>drop@", "L6:arrow:")] {
        both(&svg, mark, at, |s| {
            s.contains("opy from count to drop") && !s.contains("loop ends")
        });
    }
}

const STALE: &str = r#"fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    let x = it.next();
    v.push(4);
}
"#;

#[test]
fn iterator_after_conflicting_call() {
    // bw0, issued for v in iter_mut, is invalidated by the push receiver.
    // The it line spans both sides of push. Only a later use conflicts.
    probe(&STALE.replace("v.push(4);", "drop(it); v.push(4);"), None);
    probe(
        &STALE.replace("v.push(4);", "v.push(4); drop(it);"),
        Some("E0499"),
    );
    let svg = draw("stale", STALE);
    both(&svg, "it@", "L3-5:line:", |s| {
        s.contains("owns its IterMut")
            && s.contains("can’t use it after push on L4")
            && s.contains("v mutably borrowed")
    });
    both(&svg, "it@", "L2-3:line:", |s| !s.contains("can’t use it"));
}

#[test]
fn option_item_after_conflicting_call() {
    // Even a discriminant query keeps the borrow live. No assumption
    // about which variant was returned by next is justified here.
    for usage in ["let _ = x.is_some();", "drop(x);"] {
        probe(
            &STALE.replace("v.push(4);", &format!("{usage} v.push(4);")),
            None,
        );
        probe(
            &STALE.replace("v.push(4);", &format!("v.push(4); {usage}")),
            Some("E0499"),
        );
    }
    let svg = draw("stale", STALE);
    both(&svg, "x@", "L3-5:line:", |s| {
        s.contains("can’t use x after push on L4")
            && s.contains("v mutably borrowed")
            && !s.contains("x holds a mutable reference")
    });
}

#[test]
fn conflict_through_a_reference() {
    // #1152. push reborrows *r. Neither the iterator nor its result
    // can extend the previous mutable reborrow of the same place.
    let src = include_str!("../../../rustviz-plugin/tests/known_bugs/1152_iter_mut_through_ref.rs");
    for name in ["it", "_x"] {
        probe(
            &src.replace("r.push(4);", &format!("r.push(4); drop({name});")),
            Some("E0499"),
        );
    }
    let svg = draw("through_ref", src);
    for name in ["it", "_x"] {
        both(&svg, &format!("{name}@"), "L7-9:line:", |s| {
            s.contains(&format!("can’t use {name} after push on L8"))
                && s.contains("*r mutably borrowed")
        });
    }
}

const TWO_LOOPS: &str = r#"fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    while let Some(x) = it.next() { *x += 1; }
    let mut it2 = v.iter_mut();
    while let Some(y) = it2.next() { *y += 1; }
    drop(v);
}
"#;

fn second_loop(text: &str) -> bool {
    text.contains("it2.next() returns Some after it.next() returned None")
        && !text.contains("matching None then Some")
}

fn both_finished(text: &str) -> bool {
    text.contains("it.next() and then it2.next() return None")
        && !text.contains("both tests match None")
}

#[test]
fn two_next_calls_have_distinct_receivers() {
    // In the reduction bb4 -> bb5 tests _8. bb13 -> bb14 tests _21,
    // a separate next call. The second borrow alone blocks the middle push.
    probe(
        &TWO_LOOPS.replace("let mut it2", "v.push(0); let mut it2"),
        None,
    );
    probe(
        &TWO_LOOPS.replace("*y += 1", "v.push(0); *y += 1"),
        Some("E0499"),
    );
    probe(&TWO_LOOPS.replace("drop(v);", "v.push(0); drop(v);"), None);
    let svg = draw("loops", TWO_LOOPS);
    both(&svg, "next>y@", "L5:arrow:", second_loop);
    both(&svg, "y@", "L5:dot:", second_loop);
    both(&svg, "v@", "L6:dot:", |s| {
        both_finished(s) && s.contains("drop")
    });
    both(&svg, "v>drop@", "L6:arrow:", both_finished);
    both(&svg, "next>x@", "L3:arrow:", |s| !s.contains("it2"));
}

#[test]
fn reused_item_name_does_not_join_two_loops() {
    let src = include_str!("../../../rustviz-plugin/tests/same_name_bindings_1400.rs");
    let svg = draw("same_name", src);
    both(&svg, "next>e@", "L82:arrow:", second_loop);
    both(&svg, "v@", "L85:dot:", both_finished);
    both(&svg, "v@", "L85:call:", both_finished);
    // Both e names are local to their loops. The first call cannot
    // already be selecting the second loop’s item.
    both(&svg, "next>e@", "L78:arrow:", |s| !s.contains("it2"));
}

#[test]
fn changing_a_field_does_not_replace_the_borrow_checkers_holder() {
    let src = r#"struct Cursor<'a> { slice: &'a str }
fn f(mut first: String, second: String) {
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
"#;
    let field = "cur.slice = &second;";
    probe(
        &src.replace(field, "cur.slice = &second; first.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(field, "cur = Cursor { slice: &second }; first.push('?');"),
        None,
    );
    let svg = draw("cursor", src);
    both(&svg, "first@", "L6-8:line:", |s| {
        s.contains("cur.slice")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
}

#[test]
fn borrowed_for_next_pass_even_after_field_overwrite() {
    let src = r#"// Two lenders and a projected write.
struct Cursor<'a> {
    slice: &'a str,
}

fn main() {
    let mut first = String::from("one");
    let second = String::from("two");
    let mut cur = Cursor { slice: &first };
    for i in 0..2 {
        let _ = cur.slice.len();
        if i == 0 {
            cur.slice = &second;
        }
    }
    first.push('!');
}
"#;
    // The field assignment keeps the old loan tracked, even though
    // rustc has stored a pointer derived from second into cur.slice.
    let field = "cur.slice = &second;";
    probe(
        &src.replace(field, "cur.slice = &second; first.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(field, "cur = Cursor { slice: &second }; first.push('?');"),
        None,
    );
    let svg = draw("across_iterations", src);
    both(&svg, "first@", "L12-14:line:", |s| {
        s.contains("cur.slice")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
    both(&svg, "first@", "L10-12:line:", |s| {
        !s.contains("through cur")
    });
}

#[test]
fn shared_lifetime_is_not_result_identity() {
    let src = r#"// The two bodies return the same input, but only the first signature ties both.
fn always_first_tied<'a>(a: &'a str, _b: &'a str) -> &'a str {
    a
}

fn always_first_free<'a, 'b>(a: &'a str, _b: &'b str) -> &'a str {
    a
}

fn main() {
    let a = String::from("left");
    let mut b = String::from("right");
    let r1 = always_first_free(&a, &b);
    b.push('!');
    let _ = r1.len();
    let r2 = always_first_tied(&a, &b);
    let _ = r2.len();
    b.push('?');
}
"#;
    for (anchor, expected) in [("b.push('!');", None), ("let _ = r2.len();", Some("E0502"))] {
        probe(
            &src.replace(anchor, &format!("let _ = &mut b; {anchor}")),
            expected,
        );
    }
    let svg = draw("tied_result", src);
    both(&svg, "b@", "L16-17:line:", |s| {
        s.contains("b immutably borrowed") && s.contains("r2") && !s.contains("through r2")
    });
    assert!(svg.contains("signature keeps b immutably borrowed"));
    both(&svg, "b@", "L13-14:line:", |s| !s.contains("borrowed"));
}

#[test]
fn first_call_blocks_both_values() {
    let calls = "v.push(4);\n    v.push(5);\n    v.clear();";
    let src = STALE.replace("v.push(4);", calls);
    for name in ["it", "x"] {
        let use_it = format!("drop({name});");
        probe(&src.replace(calls, &format!("{use_it} {calls}")), None);
        probe(
            &src.replace("v.push(5);", &format!("{use_it} v.push(5);")),
            Some("E0499"),
        );
    }
    let svg = draw("first_call", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-7:line:", |s| {
            s.contains("after push on L4") && !s.contains("clear")
        });
    }
}

#[test]
fn second_iterator_uses_the_written_method() {
    let src = STALE.replace("v.push(4);", "let again = v.iter_mut();\n    drop(again);");
    let svg = draw("two_borrows", &src);
    for name in ["it", "x"] {
        probe(
            &src.replace("drop(again);", &format!("drop(again); drop({name});")),
            Some("E0499"),
        );
        both(&svg, &format!("{name}@"), "L3-6:line:", |s| {
            s.contains("after iter_mut on L4") && !s.contains("deref")
        });
    }
}

#[test]
fn shared_iterator_and_copied_item_have_different_limits() {
    let src = STALE.replace("iter_mut()", "iter()");
    probe(
        &src.replace("v.push(4);", "v.push(4); let _ = x.is_some();"),
        Some("E0502"),
    );
    let svg = draw("shared", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains("after push on L4") && s.contains("v immutably borrowed")
        });
    }
    // The adapter still borrows the vector. Its item is now i32.
    let copied = src
        .replace("v.iter()", "v.iter().copied()")
        .replace("v.push(4);", "v.push(4);\n    drop(x);");
    probe(&copied, None);
    probe(&copied.replace("drop(x);", "drop(it);"), Some("E0502"));
    let svg = draw("copied_item", &copied);
    both(&svg, "it@", "L3-6:line:", |s| {
        s.contains("after push on L4")
    });
    both(&svg, "x@", "L3-5:line:", |s| !s.contains("can’t use"));
}

#[test]
fn a_read_can_conflict_but_an_unrelated_write_cannot() {
    let src = STALE.replace("v.push(4);", "let _ = v.len();");
    probe(
        &src.replace("v.len();", "v.len(); drop(it);"),
        Some("E0502"),
    );
    let svg = draw("read_conflict", &src);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains("after len on L4") && s.contains("v mutably borrowed")
        });
    }
    let disjoint = STALE
        .replace("mut v:", "mut other: Vec<i32>, mut v:")
        .replace("v.push(4);", "other.push(4);\n    drop(x);\n    drop(it);");
    probe(&disjoint, None);
    let svg = draw("disjoint", &disjoint);
    for name in ["it", "x"] {
        both(&svg, &format!("{name}@"), "L3-", |s| {
            !s.contains("can’t use")
        });
    }
}

#[test]
fn replacing_or_moving_the_lender_closes_the_window() {
    for (op, why, error) in [
        ("v = vec![];", "the assignment", "E0506"),
        ("drop(v);", "the move", "E0505"),
    ] {
        let src = STALE.replace("v.push(4);", op);
        let svg = draw("change_lender", &src);
        for name in ["it", "x"] {
            probe(&src.replace(op, &format!("drop({name}); {op}")), None);
            probe(
                &src.replace(op, &format!("{op} drop({name});")),
                Some(error),
            );
            let line = if op == "drop(v);" && name == "x" {
                "L4-5:line:"
            } else {
                "L3-5:line:"
            };
            both(&svg, &format!("{name}@"), line, |s| {
                s.contains(&format!("after {why} on L4")) && s.contains("v mutably borrowed")
            });
        }
    }
}

#[test]
fn conditional_item_use_can_end_before_a_conflict() {
    let src = STALE.replace(
        "v.push(4);",
        "if let Some(item) = x {\n        *item += 1;\n    }\n    v.push(4);",
    );
    probe(&src.replace("v.push(4);", "drop(it); v.push(4);"), None);
    probe(
        &src.replace("v.push(4);", "v.push(4); drop(it);"),
        Some("E0499"),
    );
    let svg = draw("join_before_push", &src);
    both(&svg, "it@", "L6-8:line:", |s| {
        s.contains("after push on L7")
    });
    both(&svg, "it@", "L4-6:line:", |s| !s.contains("can’t use"));
}

#[test]
fn same_loan_limit_on_a_later_stroke() {
    let src = TWO_LOOPS
        .replace("drop(v);", "v.push(4);\n    drop(v);")
        .replace("it2", "other");
    // Using the first iterator even before push conflicts with the
    // second iter_mut, while the second iterator is still usable.
    probe(&src.replace("v.push", "drop(it); v.push"), Some("E0499"));
    probe(&src.replace("v.push", "drop(other); v.push"), None);
    probe(
        &src.replace("drop(v);", "drop(other); drop(v);"),
        Some("E0499"),
    );
    let svg = draw("two_loans", &src);
    both(&svg, "it@", "L5-8:line:", |s| {
        s.contains("after iter_mut on L4")
    });
    both(&svg, "other@", "L5-8:line:", |s| {
        s.contains("after push on L6")
    });
    both(&svg, "next>y@", "L5:arrow:", |s| {
        s.contains("other.next() returns Some after it.next() returned None")
    });

    // An unrelated inherent method with the same spelling and return
    // type is not the lang item, even if it also borrows its receiver.
    let inherent = r#"struct Counter;
impl Counter {
    fn next(&mut self) -> Option<u8> { None }
}
fn f(mut it: Counter, mut it2: Counter) {
    while let Some(x) = it.next() { drop(x); }
    while let Some(y) = it2.next() { drop(y); }
    drop(it2);
}
"#;
    let svg = draw("inherent", &inherent);
    both(&svg, "next>y@", "L7:arrow:", |s| !s.contains("it2.next()"));
}

#[test]
fn signature_ties_also_apply_after_a_conversion() {
    // The argument of longest is an unnamed as_str result. The other
    // argument is already a reference. Their formal lifetimes match.
    let src = include_str!("../../../rustviz-plugin/tests/book/c10_06_longest.rs");
    probe(
        &src.replace("println!", "drop(string1); println!"),
        Some("E0505"),
    );
    let line = src.lines().find(|l| l.contains("println!")).unwrap();
    probe(&src.replace(line, "    drop(string1);"), None);
    let svg = draw("converted_signature", src);
    both(&svg, "string1@", "L8-9:line:", |s| {
        s.contains("string1 immutably borrowed")
            && s.contains("result")
            && !s.contains("through result")
    });
}

const BREAK: &str = r#"pub fn f(v: Vec<String>, s: String) {
    for t in v {
        if t.is_empty() {
            drop(s);
            break;
        }
        drop(t);
    }
    let n = 1;
}
"#;

fn check_loop_exits(svg: &str) {
    both(svg, "(temporary)@", "L5:dot:exit_path_drop", |s| {
        s.contains("if t.is_empty()") && s.contains("iterator") && s.contains("drop")
    });
    both(svg, "(temporary)@", "L8:dot:temporary_drop", |s| {
        s.contains("iterator")
            && s.contains("early exit")
            && s.contains("next()")
            && s.contains("None")
            && (s.contains("once") || s.contains("One iterator drop"))
    });
}

#[test]
fn breaking_and_running_out_of_items_share_one_iterator_drop() {
    // NLL bb4 -> bb6 -> bb8 and the path from bb11 via the item
    // destructor both lead to bb18[3], drop(_6). The item is separate.
    for anchor in ["break;", "let n = 1;"] {
        probe(
            &BREAK.replace(anchor, &format!("let _ = &v; {anchor}")),
            Some("E0382"),
        );
    }
    let svg = draw("forbreak", BREAK);
    check_loop_exits(&svg);
    both(&svg, "(temporary)>t@", "L2:arrow:", |s| {
        s.contains("iterator item") && s.contains("to t")
    });
    both(&svg, "v>(temporary)@", "L2:arrow:", |s| {
        s.contains("from v to the for loop")
    });
    // With no other exit, don't invent an alternative.
    let straight = BREAK.replace(
        "        if t.is_empty() {\n            drop(s);\n            break;\n        }\n",
        "",
    );
    let svg = draw("straight", &straight);
    both(&svg, "(temporary)@", ":dot:temporary_drop", |s| {
        !s.contains("early exit")
    });
}

#[test]
fn a_drain_keeps_the_vector_borrowed_until_the_same_exit() {
    let src = BREAK
        .replace("f(v:", "f(mut v:")
        .replace("in v {", "in v.drain(..) {")
        .replace("let n = 1;", "v.clear();");
    probe(&src, None);
    probe(&src.replace("break;", "v.clear(); break;"), Some("E0499"));
    let svg = draw("drain_exit", &src);
    check_loop_exits(&svg);
    both(&svg, "t@", "L2:dot:acquire", |s| {
        s.contains("moved from the iterator’s next item")
    });
}

#[test]
fn replacing_a_holder_restores_use_of_its_new_value() {
    let src = r#"fn f(mut data: Vec<i32>, more: Vec<i32>) {
    let mut it = data.iter();
    let mut x = it.next();
    data.push(4);
    it = more.iter();
    x = it.next();
    drop(x);
    drop(it);
}
"#;
    probe(src, None);
    for action in ["drop(it);", "let _ = x.is_some();"] {
        probe(
            &src.replace("data.push(4);", &format!("data.push(4); {action}")),
            Some("E0502"),
        );
    }
    let svg = draw("reassigned", src);
    both(&svg, "it@", "L3-5:line:", |s| {
        s.contains("this value of it after push on L4")
    });
    both(&svg, "x@", "L3-6:line:", |s| {
        s.contains("this value of x after push on L4")
    });
    both(&svg, "it@", "L6-8:line:", |s| !s.contains("can’t use"));
    both(&svg, "x@", "L6-7:line:", |s| !s.contains("can’t use"));
}

#[test]
fn tuple_field_write_and_whole_replacement_differ() {
    let src = r#"fn f(mut first: String, second: String) {
    let mut cur = (&first, 0);
    cur.0 = &second;
    let _ = cur.0.len();
    first.push('!');
}
"#;
    let replace = src.replace("cur.0 = &second;", "cur = (&second, 0);");
    let check = |s: &str| {
        s.replace(
            "let _ = cur.0.len();",
            "first.push('?'); let _ = cur.0.len();",
        )
    };
    probe(&check(src), Some("E0502"));
    probe(&check(&replace), None);
    let svg = draw("tuple_field", src);
    both(&svg, "first@", "L3-4:line:", |s| {
        s.contains("cur.0")
            && s.contains("first")
            && s.contains("immutably borrowed")
            && !s.contains("through cur")
    });
    let svg = draw("whole_tuple", &replace);
    both(&svg, "first@", "L2-5:line:full_privilege", |s| {
        s.contains("owns its String") && !s.contains("borrowed")
    });
}

#[test]
fn projected_holder_stays_unnamed_until_the_end_of_its_let() {
    let src = r#"struct Holder<'a> { field: &'a String }
fn f(mut left: String, right: String) {
    let mut holder = Holder {
        field: &left
    };
    holder.field = &right;
    let n = holder.field.len();
    left.push('!');
}
"#;
    let edit = "holder.field = &right;";
    probe(
        &src.replace(edit, "holder.field = &right; left.push('?');"),
        Some("E0502"),
    );
    probe(
        &src.replace(edit, "holder = Holder { field: &right }; left.push('?');"),
        None,
    );
    let svg = draw("let_holder", src);
    // On L4 the old loan exists but the binding isn't ready to name.
    both(&svg, "left@", "L4-5:line:", |s| {
        s.contains("left")
            && s.contains("borrow")
            && !s.contains("holder")
            && !s.contains("of .")
            && !s.trim_start().starts_with("keep ")
    });
    both(&svg, "left@", "L6-7:line:", |s| {
        s.contains("holder.field") && s.contains("left immutably borrowed")
    });
}

#[test]
fn multiline_call_names_only_the_completed_result() {
    let src = r#"fn choose<'a>(x: &'a str, _y: &'a str) -> &'a str { x }

fn f(left: String, right: String) {
    let answer = choose(
        &left,
        &right
    );
    let n = answer.len();
}
"#;
    let use_answer = "let n = answer.len();";
    probe(
        &src.replace(use_answer, "drop(right); let n = answer.len();"),
        Some("E0505"),
    );
    probe(
        &src.replace(use_answer, "let n = answer.len(); drop(right);"),
        None,
    );
    let svg = draw("let_result", src);
    both(&svg, "right@", "L6-7:line:", |s| {
        s.contains("right")
            && s.contains("borrow")
            && !s.contains("answer")
            && !s.contains("for .")
            && !s.trim_start().starts_with("keep ")
    });
    both(&svg, "right@", "L7-8:line:", |s| {
        s.contains("right immutably borrowed") && s.contains("answer") && !s.contains("through")
    });
}

#[test]
fn a_mutable_result_can_also_keep_two_lenders_borrowed() {
    let src = r#"fn choose<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a mut i32 { x }
fn f(mut left: i32, mut right: i32) {
    let answer = choose(&mut left, &mut right);
    *answer += 1;
    drop(answer);
    right += 1;
}
"#;
    // The returned reference points to left. The signature also keeps
    // the loan of right live until the result's last direct use.
    probe(src, None);
    probe(
        &src.replace("drop(answer);", "right += 1; drop(answer);"),
        Some("E0503"),
    );
    probe(
        &src.replace("_y: &'a mut", "_y: &mut")
            .replace("drop(answer);", "right += 1; drop(answer);"),
        None,
    );
    let svg = draw("tied_mutable", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-5:line:", |s| {
            s.contains(&format!("{name} mutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
                && s.contains("direct")
        });
    }
}

#[test]
fn conditional_item_drop_does_not_hide_the_iterator_exit_test() {
    // Reduced from exit_maybe_moved_1194. The outer test in bb9
    // selects the break. Both outcomes of bb10 reach bb14, where
    // the possibly moved k is distinct from the iterator in bb21.
    let src = r#"fn at_break(v: Vec<i32>) {
    for x in v {
        let k = String::from("a");
        if x > 1 {
            if x > 2 {
                drop(k);
            }
            break;
        }
        println!("{}", k);
    }
}
"#;
    probe(src, None);
    for var in ["v", "k"] {
        probe(
            &src.replace("break;", &format!("let _ = &{var}; break;")),
            Some("E0382"),
        );
    }
    for (outer, inner) in [("x > 1", "x > 2"), ("x < 1", "x < 0")] {
        let code = src.replace("x > 1", outer).replace("x > 2", inner);
        let svg = draw("guarded_break", &code);
        // The SVG markup still holds the viewer's escaped text.
        let (outer, inner) = (replay::escape(outer), replay::escape(inner));
        both(&svg, "(temporary)@", "L8:dot:exit_path_drop", |s| {
            s.contains(&outer)
                && !s.contains(&inner)
                && s.contains("iterator")
                && s.contains("drop")
        });
        both(&svg, "(temporary)@", "L11:dot:temporary_drop", |s| {
            s.contains("early exit") && s.contains("None") && !s.contains(&outer)
        });
    }
    let svg = draw("no_break", &src.replace("break;", "continue;"));
    both(&svg, "(temporary)@", "L11:dot:temporary_drop", |s| {
        !s.contains("early exit") && !s.contains(&replay::escape("x >"))
    });
}

#[test]
fn replacing_a_reference_through_an_iterator_item_preserves_the_loan() {
    // #1395. The Vec contains just one element. Writing through slot
    // changes that element to &second. A use of refs still keeps the
    // original borrow of first live across this assignment.
    let code = r#"fn replace(mut first: String, second: String) {
    let mut refs = vec![&first];
    let slot = refs.iter_mut().next().unwrap();
    *slot = &second;
    println!("{:?}", refs);
    first.push('!');
}
"#;
    for source in [
        code.to_owned(),
        code.replace("vec![&first]", "vec![(&first, 0)]")
            .replace("*slot =", "slot.0 ="),
    ] {
        probe(&source, None);
        let before = source.replace("    println!", "    first.push('!');\n    println!");
        probe(&before, Some("E0502"));
        let svg = draw("write_through_item", &source);
        both(&svg, "first@", "L2-5:line:partial_privilege", |s| {
            s.contains("first")
                && s.contains("refs")
                && s.contains("borrowed")
                && !s.contains("through refs")
        });
    }
    // Replacing the whole container kills the previous loan instead.
    let replaced = code
        .replace("*slot = &second;", "refs = vec![&second];")
        .replace("    println!", "    first.push('!');\n    println!");
    probe(&replaced, None);
}

#[test]
fn replacing_an_aggregate_field_can_leave_its_old_loan_live() {
    // #655. A field with its own lifetime is replaced as a unit.
    // Using the outer struct, even its integer field alone, keeps the
    // original lender borrowed. Reassigning the entire holder ends it.
    let src = r#"struct Part<'a> { r: &'a String }
struct Holder<'a> { inner: Part<'a>, n: i32 }
fn run(mut source: String, other: String) {
    let mut holder = Holder { inner: Part { r: &source }, n: 1 };
    let new_part = Part { r: &other };
    holder.inner = new_part;
    println!("{} {}", holder.inner.r, holder.n);
    source.push('!');
}
"#;
    probe(src, None);
    let early = src.replace("    println!", "    source.push('!');\n    println!");
    probe(&early, Some("E0502"));
    probe(
        &early.replace(
            "holder.inner = new_part;",
            "holder = Holder { inner: new_part, n: 1 };",
        ),
        None,
    );
    probe(
        &src.replace("source.push('!');", "source.push('!'); drop(holder.n);"),
        Some("E0502"),
    );
    let svg = draw("replace_part", src);
    both(&svg, "source@", "L4-7:line:partial_privilege", |s| {
        s.contains("holder.inner")
            && s.contains("source")
            && s.contains("borrowed")
            && !s.contains("through holder")
    });
    let call = src.replace(
        "    let new_part = Part { r: &other };",
        "    fn new_part(s: &String) -> Part<'_> { Part { r: s } }",
    );
    let call = call.replace("= new_part;", "= new_part(&other);");
    probe(&call, None);
    probe(
        &call.replace("    println!", "    source.push('!');\n    println!"),
        Some("E0502"),
    );
    let svg = draw("replace_with_call", &call);
    both(&svg, "source@", "L4-7:line:partial_privilege", |s| {
        s.contains("holder") && s.contains("source") && !s.contains("through holder")
    });
}

#[test]
fn return_ties_need_not_be_the_only_two_arguments() {
    // Use the formal lifetime on arguments 1 and 3. The intervening
    // bool has no bearing on the lifetime of answer.
    let src = r#"fn first<'a>(x: &'a String, _flag: bool, _y: &'a String) -> &'a String { x }
fn run(left: String, mut right: String) {
    let answer = first(&left, false, &right);
    println!("{}", answer);
    right.push('!');
}
"#;
    let early = |s: &str| s.replace("    println!", "    right.push('!');\n    println!");
    probe(src, None);
    probe(&early(src), Some("E0502"));
    let free = src.replace("_y: &'a String", "_y: &String");
    probe(&early(&free), None);
    let svg = draw("three_arguments", src);
    for input in ["left", "right"] {
        both(&svg, &format!("{input}@"), "L3-4:line:", |s| {
            s.contains(&format!("{input} immutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
    let svg = draw("one_tie", &free);
    assert!(!svg.contains("right immutably borrowed for answer"));
    assert!(!svg.contains("answer keeps right"));
    let more = src
        .replace("_flag: bool", "_other: &'a String")
        .replace("run(left:", "run(other: String, left:")
        .replace("false,", "&other,");
    probe(&more, None);
    probe(&early(&more), Some("E0502"));
    let svg = draw("three_ties", &more);
    for input in ["left", "other", "right"] {
        both(&svg, &format!("{input}@"), "L3-4:line:", |s| {
            s.contains(&format!("{input} immutably borrowed")) && s.contains("answer")
        });
    }
}

#[test]
fn an_unrelated_parameter_can_separate_two_mutable_ties() {
    // If the signature returns a shared reference, retain the
    // distinction between its permission and the inputs' loans.
    let shared = r#"fn first<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, &mut right);
    println!("{}", answer);
    right += 1;
}
"#;
    for code in [
        shared.to_owned(),
        shared
            .replace("_y:", "_flag: bool, _y:")
            .replace(", &mut right", ", true, &mut right"),
    ] {
        probe(&code, None);
        probe(
            &code.replace("println!", "right += 1; println!"),
            Some("E0503"),
        );
        let svg = draw("shared_result", &code);
        both(&svg, "right@", "L3-4:line:", |s| {
            s.contains("immutable reference answer")
                && s.contains("right")
                && (s.contains("mutable borrow of right") || s.contains("right mutably borrowed"))
                && s.contains("direct")
        });
    }
    let src = r#"fn first<'a>(x: &'a mut i32, _flag: bool, _y: &'a mut i32) -> &'a mut i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, false, &mut right);
    *answer += 1;
    right += 1;
}
"#;
    probe(src, None);
    probe(
        &src.replace("*answer +=", "right += 1; *answer +="),
        Some("E0503"),
    );
    let svg = draw("mutable_ties", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-4:line:", |s| {
            s.contains(&format!("{name} mutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
                && s.contains("direct")
        });
    }
}

#[test]
fn an_absent_result_can_keep_an_input_borrowed() {
    // answer contains no reference at all. The type still makes a
    // subsequent use of answer depend on the loan of right.
    let src = r#"fn none<'a>(_x: &'a String, _y: &'a String) -> Option<&'a String> { None }
fn run(left: String, mut right: String) {
    let answer = none(&left, &right);
    println!("{:?}", answer);
    right.push('!');
}
"#;
    let early = src.replace("    println!", "    right.push('!');\n    println!");
    probe(src, None);
    probe(&early, Some("E0502"));
    probe(&early.replace("Option<&'a", "Option<&'static"), None);
    let svg = draw("always_none", src);
    for name in ["left", "right"] {
        both(&svg, &format!("{name}@"), "L3-4:line:", |s| {
            s.contains(&format!("{name} immutably borrowed"))
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
    let svg = draw(
        "unrelated_lifetime",
        &src.replace("Option<&'a", "Option<&'static"),
    );
    assert!(!svg.contains("right immutably borrowed for"));
    assert!(!svg.contains("answer keeps right"));
}

#[test]
fn a_returned_enum_can_use_its_empty_or_error_variant() {
    let src = r#"fn failure<'a>(_x: &'a String) -> Result<&'a String, i32> { Err(1) }
fn run(mut right: String) {
    let answer = failure(&right);
    println!("{:?}", answer);
    right.push('!');
}
"#;
    let custom = format!(
        "#[derive(Debug)] enum Response<'a> {{ Empty, Found(&'a String) }}\n{}",
        src.replace("Result<&'a String, i32>", "Response<'a>")
            .replace("Err(1)", "Response::Empty")
    );
    for (code, line) in [(src, "L3-4:line:"), (custom.as_str(), "L4-5:line:")] {
        probe(code, None);
        let early = code.replace("    println!", "    right.push('!');\n    println!");
        probe(&early, Some("E0502"));
        let svg = draw("other_variant", code);
        both(&svg, "right@", line, |s| {
            s.contains("right immutably borrowed")
                && s.contains("answer")
                && !s.contains("through answer")
        });
    }
}

#[test]
fn matching_an_option_keeps_the_borrow_even_for_a_missing_index() {
    let src = include_str!("../../../rustviz-plugin/tests/book/c8_03_vec_get_match.rs");
    for code in [src.to_owned(), src.replace("get(2)", "get(99)")] {
        let code = code.replace("let v =", "let mut v =");
        probe(&code, None);
        probe(
            &code.replace("match third", "let _ = v.len(); match third"),
            None,
        );
        probe(
            &code.replace("match third", "v.push(6); match third"),
            Some("E0502"),
        );
        probe(
            &code.replace("match third", "drop(v); match third"),
            Some("E0505"),
        );
        let svg = draw("item_or_none", &code);
        both(&svg, "v@", "L3-4:line:", |s| {
            s.contains("third")
                && s.contains("v immutably borrowed")
                && !s.contains("through third")
        });
    }
}

// The loop header also has the initial loan. At the end of the body,
// borrowck has only the loan from the assignment on this predecessor.
const LOOP_LOAN: &str = r#"pub fn f(mut a: String, mut b: String, v: Vec<bool>) {
    let mut r = &mut a;
    for swap in v {
        r.push('?');
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
    }
    r.clear();
}
"#;

fn check_renewal(source: &str, change: &str) {
    let before = source.replace(change, &format!("        a.clear();\n{change}"));
    let after = source.replace(change, &format!("{change}\n        a.clear();"));
    probe(&before, None);
    probe(&after, Some("E0499"));
}

#[test]
fn loop_back_edge_after_reference_reassignment() {
    check_renewal(LOOP_LOAN, "        r = &mut a;");
    let svg = draw("lateref", LOOP_LOAN);
    both(&svg, "a@", "L9-10:line:", |s| {
        s.contains("L9’s mutable borrow of a")
            && !s.contains("L2")
            && s.contains("can’t use it directly")
    });
    both(&svg, "a@", "L2-3:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });

    // Without this replacement the original loan really can reach the
    // loop head along the same edge. The use itself is not its issuer.
    let retained = LOOP_LOAN.replace("        r = &mut a;", "        r.push('!');");
    let svg = draw("retained", &retained);
    both(&svg, "a@", "L8-10:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });
}

const LOOP_REBORROW: &str = r#"pub fn f(a: &mut String, b: &mut String, v: Vec<bool>) {
    let mut r = &mut *a;
    for flag in v {
        r.clear();
        if flag {
            r = &mut *b;
            continue;
        }
        r = &mut *a;
    }
    r.clear();
    a.clear();
    b.clear();
}
"#;

#[test]
fn loop_back_edge_after_parameter_reborrow() {
    let source = LOOP_REBORROW;
    check_renewal(source, "        r = &mut *a;");
    let svg = draw("rswitch", source);
    both(&svg, "a@", "L9-10:line:", |s| {
        s.contains("L9")
            && !s.contains("L2")
            && s.contains("reborrow")
            && s.contains("can’t access *a through a")
    });
    both(&svg, "a@", "L2-3:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });
}

#[test]
fn loop_back_edge_with_initial_reference_moved_from_a_temporary() {
    let source = r#"pub fn f(mut a: String, mut b: String, picks: Vec<bool>) {
    let mut current;
    current = &mut a;
    for pick in picks {
        current.clear();
        if pick {
            current = &mut b;
            continue;
        }
        current = &mut a;
    }
    current.push('!');
}
"#;
    check_renewal(source, "        current = &mut a;");
    let svg = draw("separate", source);
    both(&svg, "a@", "L10-11:line:", |s| {
        s.contains("L10’s mutable borrow of a")
            && !s.contains("L3")
            && s.contains("can’t use it directly")
    });
    both(&svg, "a@", "L3-4:line:", |s| {
        s.contains("L3") && !s.contains("L10")
    });
}

#[test]
fn loop_back_edge_after_a_use_of_the_new_reference() {
    let code = LOOP_LOAN.replace(
        "        r = &mut a;",
        "        r = &mut a;\n        r.push('!');",
    );
    check_renewal(&code, "        r = &mut a;");
    let svg = draw("later", &code);
    both(&svg, "a@", "L9-11:line:", |s| {
        s.contains("L9’s mutable borrow of a")
            && !s.contains("L2")
            && s.contains("can’t use it directly")
    });
}

// Each end is the end of a *possible* loan. The call can use the
// initial reference or a later replacement, and another path carries b.
fn check_loop_end_pair(source: &str, place: &str, call: &str) {
    for statement in [call, "\n    r.clear();"] {
        let at = source.find(statement).unwrap();
        for (point, expected) in [(at, Some("E0499")), (at + statement.len(), None)] {
            let mut variant = source.to_owned();
            variant.insert_str(point, "\n        a.clear();\n");
            probe(&variant, expected);
        }
    }
    let svg = draw("loop_end_pair", source);
    for (dot, path) in [
        ("L4:dot:mutable_reacquire", "On each pass"),
        ("L11:dot:mutable_reacquire", "After the loop"),
    ] {
        both(&svg, "a@", dot, |s| {
            s.contains(path)
                && s.contains(&format!(
                    "L2’s possible mutable borrow of {place} created for r"
                ))
                && s.contains(&format!("L9’s possible mutable borrow of {place}"))
                && s.matches("possible mutable borrow").count() == 2
                && !s.contains("L6’s")
        });
    }
}

#[test]
fn possible_loop_ends_name_initial_and_later_loans() {
    check_loop_end_pair(LOOP_LOAN, "a", "        r.push('?');");
}

#[test]
fn possible_loop_ends_preserve_the_dereferenced_lender() {
    check_loop_end_pair(LOOP_REBORROW, "*a", "        r.clear();");
}

// On the next pass the same reference may come from either update.
// A place still has a restriction, but no single issue covers the
// entire merged stroke. Check the direct access before and after use.
fn check_merged_reference(source: &str, base: &str, place: &str, effect: &str, call: &str) {
    for statement in [call, "\n    r.clear();"] {
        let at = source.find(statement).unwrap();
        for (point, expected) in [(at, Some("E0499")), (at + statement.len(), None)] {
            let mut variant = source.to_owned();
            variant.insert_str(point, &format!("\n        {base}.clear();\n"));
            probe(&variant, expected);
        }
    }
    let svg = draw("mixed_reference", source);
    for at in ["L3-4:line:", "L10-11:line:"] {
        both(&svg, &format!("{base}@"), at, |s| {
            s.contains("mutable borrow")
                && s.contains(place)
                && s.contains(effect)
                && !["L2", "L6", "L9"].iter().any(|line| s.contains(line))
        });
    }
}

#[test]
fn reassigned_local_at_loop_header_and_exit() {
    check_merged_reference(
        LOOP_LOAN,
        "a",
        "a",
        "can’t use a as a whole",
        "        r.push('?');",
    );
}

#[test]
fn reassigned_parameter_at_loop_header_and_exit() {
    check_merged_reference(
        LOOP_REBORROW,
        "a",
        "*a",
        "can’t use *a through a",
        "        r.clear();",
    );
}

const LOOP_RANGE: &str = r#"pub fn f(mut x: Vec<i32>, mut y: Vec<i32>, n: usize) {
    let mut r = &mut x;
    for i in 0..n {
        r.push(1);
        if i % 2 == 0 {
            r = &mut y;
            continue;
        }
        r = &mut x;
    }
    r.clear();
}
"#;

#[test]
fn reassigned_reference_on_range_back_edge() {
    let before = LOOP_RANGE.replace(
        "        r = &mut x;",
        "        x.push(0);\n        r = &mut x;",
    );
    let after = LOOP_RANGE.replace(
        "        r = &mut x;",
        "        r = &mut x;\n        x.push(0);",
    );
    probe(&before, None);
    probe(&after, Some("E0499"));
    let svg = draw("range_next", LOOP_RANGE);
    both(&svg, "x@", "L2-3:line:", |s| {
        s.contains("L2") && !s.contains("L9")
    });
    both(&svg, "x@", "L9-10:line:", |s| {
        s.contains("L9’s mutable borrow of x")
            && !s.contains("L2")
            && s.contains("can’t use it directly")
    });
}

#[test]
fn reassigned_reference_at_range_header_and_exit() {
    check_merged_reference(
        LOOP_RANGE,
        "x",
        "x",
        "can’t use x as a whole",
        "        r.push(1);",
    );
}

const ALTERNATIVE_BACK_EDGE: &str = r#"pub fn f(mut a: String, mut b: String, path: Vec<(bool, bool)>) {
    let mut r = &mut a;
    for (swap, again) in path {
        r.clear();
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
        if again { r = &mut b; }
    }
    r.clear();
}
"#;

// At the back edge reached without continue, r can carry either
// L9 or L10. The mutable loans issued at L2 and L6 are absent.
#[test]
fn conditional_last_store_on_the_back_edge() {
    let source = ALTERNATIVE_BACK_EDGE;
    let svg = draw("alternative", source);
    for (name, line, assignment) in [
        ("a", "L9", "        r = &mut a;"),
        ("b", "L10", "        if again"),
    ] {
        probe(
            &source.replace(
                assignment,
                &format!("        {name}.clear();\n{assignment}"),
            ),
            None,
        );
        probe(
            &source.replace(
                "    }\n    r.clear();",
                &format!("        {name}.clear();\n    }}\n    r.clear();"),
            ),
            Some("E0499"),
        );
        both(&svg, &format!("{name}@"), "L10-11:line:", |s| {
            s.contains(&format!("{line}’s mutable borrow of {name}"))
                && (s.contains("can reach here") || s.contains("may still count"))
                && s.contains("can’t use it directly")
                && !s.contains("L2")
                && !s.contains("L6")
        });
    }
}

#[test]
fn overwritten_and_continue_loans_do_not_name_the_last_borrow() {
    let source = LOOP_LOAN.replace(
        "        r = &mut a;",
        "        r = &mut a;\n        r = &mut b;",
    );
    probe(
        &source.replace(
            "        r = &mut a;",
            "        r = &mut a; a.clear(); b.clear();",
        ),
        None,
    );
    let before_close = "    }\n    r.clear();";
    for (name, error) in [("a", None), ("b", Some("E0499"))] {
        probe(
            &source.replace(
                before_close,
                &format!("        {name}.clear();\n{before_close}"),
            ),
            error,
        );
    }
    let svg = draw("overwritten", &source);
    both(&svg, "b@", "L10-11:line:", |s| {
        s.contains("L10’s mutable borrow of b")
            && s.contains("can’t use it directly")
            && !s.contains("L6")
    });
}

// Both branches assign to the same holder from the same owner. The
// pre-loop and continue loans are both absent on ordinary completion.
fn check_two_last_loans(name: &str) {
    let source = ALTERNATIVE_BACK_EDGE.replace(
        "        r = &mut a;\n        if again { r = &mut b; }",
        &format!("        if again {{\n            r = &mut {name};\n        }} else {{\n            r = &mut {name};\n        }}"),
    );
    let assignment = &format!("            r = &mut {name};");
    probe(
        &source.replace(assignment, &format!("            {name}.clear();\n{assignment}")),
        None,
    );
    for from in ["        } else {", "        }\n    }\n    r.clear();"] {
        probe(
            &source.replace(from, &format!("            {name}.clear();\n{from}")),
            Some("E0499"),
        );
    }
    let svg = draw("two_last", &source);
    both(&svg, &format!("{name}@"), "L13-14:line:", |s| {
        s.contains("mutable borrow")
            && s.contains(&format!("can’t use {name} as a whole"))
            && !["L2", "L6", "L10", "L12"].iter().any(|l| s.contains(l))
    });
    for at in ["L4:dot:mutable_reacquire", "L15:dot:mutable_reacquire"] {
        both(&svg, &format!("{name}@"), at, |s| {
            [if name == "a" { "L2" } else { "L6" }, "L10", "L12"]
                .iter().all(|l| s.contains(&format!("{l}’s possible mutable borrow of {name}")))
        });
    }
}

#[test]
fn two_last_loans_supersede_initial_on_normal_completion() {
    check_two_last_loans("a");
}

#[test]
fn two_last_loans_exclude_continue_on_normal_completion() {
    check_two_last_loans("b");
}

#[test]
fn alternative_previous_iteration_loans_keep_the_time_cue() {
    let svg = draw("continue_or_latch", ALTERNATIVE_BACK_EDGE);
    both(&svg, "b@", "L3-4:line:", |s| {
        s.contains("mutable borrow of b from the previous iteration")
            && s.contains("can’t use")
            && s.contains("directly")
            && !s.contains("L6")
            && !s.contains("L10")
    });
}

#[test]
fn last_reborrow_supersedes_continue_through_a_parameter() {
    let source = ALTERNATIVE_BACK_EDGE
        .replace("mut a: String, mut b: String", "a: &mut String, b: &mut String")
        .replace("&mut a;", "&mut *a;")
        .replace("&mut b;", "&mut *b;");
    probe(&source.replace("if again {", "b.clear(); if again {"), None);
    probe(
        &source.replace("    }\n    r.clear();", "        b.clear();\n    }\n    r.clear();"),
        Some("E0499"),
    );
    let svg = draw("branch_ref", &source);
    both(&svg, "b@", "L3-4:line:", |s| {
        s.contains("mutable borrow of *b from the previous iteration")
            && s.contains("can’t use *b through b")
            && !s.contains("L6")
            && !s.contains("L10")
    });
    both(&svg, "b@", "L10-11:line:", |s| {
        s.contains("L10") && s.contains("reborrow") && !s.contains("L6")
            && s.contains("can’t access *b through b")
    });
    both(&svg, "b@", "L12:dot:", |s| {
        s.contains("L6’s possible mutable borrow of *b")
            && s.contains("L10’s possible mutable borrow of *b")
            && s.to_lowercase().contains("no more direct uses")
    });
}

// Moving a reference-bearing aggregate and then storing a different
// reference in the same slot does not split its inferred lifetime.
// Reusing the slot keeps the first borrow live across p.push, even
// though the value now stored in other points into q.
fn check_reassigned_holder(name: &str, src: &str, stroke: &str, first: usize) {
    let action = "p.push('!');";
    assert_eq!(src.matches(action).count(), 1);
    probe(&src.replace(action, &format!("let _ = &other; {action}")), None);
    probe(
        &src.replace(action, &format!("{action} let _ = &other;")),
        Some("E0502"),
    );
    let svg = draw(name, src);
    both(&svg, "other@", stroke, |s| {
        s.contains(&format!("You can’t use this value of other after push on L{first}."))
            && s.contains("keep p immutably borrowed")
            && !s.contains("keep q ")
            && !s.contains(&format!("after push on L{}.", first + 1))
    });
}

#[test]
fn reassigned_holder_through_a_coercion() {
    check_reassigned_holder(
        "reassigned_once",
        include_str!("../../../rustviz-plugin/tests/borrow_end_nll.rs"),
        "@L21-23:line:",
        22,
    );
}

#[test]
fn reassigned_holder_stops_at_the_first_of_two_conflicts() {
    check_reassigned_holder(
        "reassigned_twice",
        include_str!("../../../rustviz-plugin/tests/borrow_struct_moved_holder.rs"),
        "@L84-87:line:",
        85,
    );
}

// If a former lender is printed as well, its old loan must not
// displace either possible source of the present reference.
fn printed_pair(svg: &str, src: &str, name: &str, row: usize, stroke: &str, lenders: &str) {
    let mut lines = src.lines().collect::<Vec<_>>();
    let print = lines[row - 1];
    assert!(print.trim_start().starts_with("println!("));
    let read = format!("let _ = &({name});");
    lines.insert(row - 1, &read);
    probe(&lines.join("\n"), None);
    lines.swap(row - 1, row);
    probe(&lines.join("\n"), Some("E0502"));
    let reason = format!("You can’t use {name} after println! on L{row}. That {lenders} mutably borrowed");
    both(svg, &format!("{name}@"), stroke, |s| {
        (s.ends_with(&format!("{reason} across the call.")) || s.ends_with(&format!("{reason}.")))
            && !s.contains("keep z ")
    });
}

#[test]
fn printed_pair_after_aggregate_assignment() {
    let src = include_str!("../../../rustviz-plugin/tests/assign_branch_reborrow_holder_1482.rs");
    let svg = draw("printed_pair", src);
    for (item, row, stroke) in [
        ("v", 24, "@L23-30:line:"),
        ("w", 64, "@L63-65:line:"),
        ("t", 105, "@L104-106:line:"),
        ("t.1", 105, "@L104-106:line:"),
        ("v2", 148, "@L147-149:line:"),
    ] {
        printed_pair(&svg, src, item, row, stroke, "would keep a or b");
    }
}

#[test]
fn printed_pair_after_a_struct_assignment() {
    let src = include_str!("../../../rustviz-plugin/tests/assign_branch_struct_fields_1483.rs");
    let svg = draw("printed_struct", src);
    printed_pair(&svg, src, "m", 119, "@L118-120:line:", "would keep a or b");
}

#[test]
fn printed_pair_after_take() {
    let src = include_str!("../../../rustviz-plugin/tests/cond_holder_local_ref_1475.rs");
    let svg = draw("printed_taken", src);
    printed_pair(&svg, src, "y5", 88, "@L87-89:line:", "could keep s1 or s2");
}

#[test]
fn the_holder_warning_fits_on_both_surfaces() {
    let source = include_str!("../../../rustviz-plugin/tests/known_bugs/1689_kept_field_loans.rs");
    let svg = draw("holder_warning", source);
    for (holder, stroke, row, lender, start) in [
        ("r", "70-72", 71, "shared", "r holds a Result."),
        ("opt", "70-72", 71, "shared", "opt holds an Option."),
        ("copied_r", "70-72", 71, "shared", "copied_r holds a Result."),
        ("copied_opt", "70-72", 71, "shared", "copied_opt holds an Option."),
        ("replacement", "90-92", 91, "assigned", ""),
        ("separate", "150-155", 154, "both", "separate holds an Option."),
        ("same", "153-155", 154, "both", "same holds an Option."),
        ("nested", "165-167", 165, "nested_item", ""),
        ("nested", "169-170", 169, "new_item", ""),
    ] {
        let mut lines = source.lines().collect::<Vec<_>>();
        let read = format!("let _ = &({holder});");
        lines.insert(row - 1, &read);
        probe(&lines.join("\n"), None);
        lines.swap(row - 1, row);
        probe(
            &lines.join("\n"),
            Some(if row == 91 { "E0499" } else { "E0502" }),
        );
        let what = if start.is_empty() {
            format!("You can’t use this value of {holder}")
        } else {
            format!("{start} You can’t use {holder}")
        };
        let (operation, across) = if holder == "nested" {
            ("the read".to_string(), "the read")
        } else {
            (
                format!("the mutable borrow of {lender}"),
                if row == 91 { "that mutable borrow" } else { "that borrow" },
            )
        };
        let how = if start.is_empty() { "mutably" } else { "immutably" };
        let base = format!(
            "{what} after {operation} on L{row}. That would keep {lender} {how} borrowed"
        );
        let key = format!("{holder}@L{stroke}:line:full_privilege");
        let doc = Document::parse(&svg).unwrap();
        let mark = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(key.as_str()))
            .unwrap();
        for (attr, expected) in [
            (replay::TEXT, format!("{base} across {across}.")),
            (replay::BRIEF, format!("{base}.")),
        ] {
            assert!(expected.split_whitespace().count() <= 25);
            assert_eq!(mark.attribute(attr), Some(expected.as_str()), "{key}");
        }
    }
}
