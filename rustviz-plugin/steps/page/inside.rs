//! Where no statement fits, an ordinary line can still pass between
//! the operands of an expression. Read its ink without using a hover.
use super::super::check_compiler;
use super::{draw, last_tracks, marks, read_joins, read_strokes, Document, Join};

const BOTH: (bool, bool) = (true, true);
const SHARED: (bool, bool) = (true, false);
const NEITHER: (bool, bool) = (false, false);

fn expect(example: &str, wants: &[Join<'_>]) {
    let page = draw(example);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let tracks = last_tracks(&code);
    let mut joins = read_joins(&doc, &tracks);
    joins.extend(read_strokes(marks(&doc, "line"), &tracks));
    for want in wants {
        let mut seen = joins.iter().filter(|j| j.0 == want.0 && j.1 == want.1);
        assert_eq!(seen.next(), Some(want), "{example} {joins:?}");
        assert_eq!(seen.next(), None);
    }
}

// One temporary borrow at a time. Keep the type and the value of
// the original operand. Require each diagnostic at both ends.
fn change(src: &str, row: usize, replacement: &str, errors: &[(&str, u64, u64)]) {
    let mut lines: Vec<_> = src.lines().collect();
    lines[row - 1] = replacement;
    check_compiler(&lines.join("\n"), errors);
}

#[test]
fn activation_and_return_share_the_end_of_the_argument_list() {
    let src = include_str!("../16/last_input.rs");
    expect(
        "16/last_input",
        &[
            (8, "pages", SHARED, false),
            (8, "old", SHARED, false),
            (10, "pages", BOTH, false),
            (10, "old", NEITHER, false),
            (18, "book", NEITHER, false),
            (18, "view", NEITHER, false),
            (20, "book", BOTH, false),
            (20, "view", NEITHER, false),
            (27, "r", SHARED, false),
            (29, "r", BOTH, false),
            (36, "pages", BOTH, false),
            (36, "old", NEITHER, false),
            (37, "pages", BOTH, false),
            (37, "old", NEITHER, false),
        ],
    );

    // During the reservation even an earlier reference works.
    change(src, 8, "{ let _ = &pages; 0 }", &[]);
    change(src, 8, "{ let _ = &mut pages; 0 }", &[("E0499", 8, 7)]);
    change(src, 8, "{ let _ = &old; 0 }", &[]);
    change(src, 10, ", { let _ = &mut pages; }).0;", &[]);
    change(src, 10, ", { let _ = &old; }).0;", &[("E0502", 7, 10)]);

    // An explicit mutable address is exclusive immediately.
    change(src, 18, "{ let _ = &book; 1 }", &[("E0502", 18, 17)]);
    change(src, 18, "{ let _ = &view; 1 }", &[("E0502", 17, 18)]);
    change(src, 20, ", { let _ = &mut book; }).0;", &[]);
    change(src, 20, ", { let _ = &view; }).0;", &[("E0502", 17, 20)]);

    // Through a pointer, after a reservation and after return.
    change(src, 27, "{ let _ = &r; 2 }", &[]);
    change(src, 27, "{ let _ = &mut r; 2 }", &[("E0499", 27, 26)]);
    change(src, 29, ", { let _ = &mut r; }).0;", &[]);

    // Unit will reach the binding only at the brace.
    change(src, 36, ", { let _ = &mut pages; }).0", &[]);
    change(src, 36, ", { let _ = &old; }).0", &[("E0502", 35, 36)]);
}

#[test]
fn the_last_use_and_the_first_conflict_need_their_own_row() {
    let src = include_str!("../17/last_loan.rs");
    expect(
        "17/last_loan",
        &[
            (6, "r", NEITHER, false),
            (6, "child", SHARED, true),
            (7, "r", SHARED, false),
            (13, "r", NEITHER, false),
            (13, "child", NEITHER, false),
            (14, "r", SHARED, false),
            (19, "r", SHARED, false),
            (27, "price", BOTH, true),
            (27, "old", SHARED, true),
            (29, "price", BOTH, false),
            (29, "old", NEITHER, false),
            (34, "price", BOTH, false),
            (34, "old", SHARED, false),
            (35, "old", SHARED, false),
            (36, "old", NEITHER, false),
        ],
    );

    // This fixed pointer still cannot be shared with its
    // exclusive child. A shared child gives a different result.
    change(src, 6, ", { let _ = &r; }).0;", &[("E0502", 6, 5)]);
    change(src, 19, ", { let _ = &r; }).0;", &[]);

    // The use of price has already invalidated old on line 26.
    change(src, 27, "{ let _ = &old; day }", &[("E0502", 26, 27)]);
    change(src, 27, "{ let _ = &price; day }", &[]);
    change(src, 27, "{ let _ = &mut price; day }", &[("E0502", 27, 26)]);
    change(src, 29, "let _ = &mut price; }", &[]);
    change(src, 29, "let _ = &old; }", &[("E0502", 26, 29)]);

    // A capture in the format string is borrowed after the
    // explicit arguments. The two calls have the same kind of dot.
    let captured = include_str!("../19/call_ends.rs");
    change(captured, 31, "{ let _ = &old; day }", &[]);
    change(captured, 33, "let _ = &old; }", &[("E0502", 30, 33)]);

    // The implicit read of a compound assignment still waits.
    change(src, 34, "{ let _ = &old; 1 }", &[]);
    change(src, 36, "let _ = &old; }", &[("E0503", 33, 36)]);
}

#[test]
fn a_dereference_requires_the_type_before_it_can_test_initialization() {
    let typed = include_str!("../17/last_loan.rs");
    let inferred = typed.replace("let child: &mut i32;", "let child;");
    check_compiler(&inferred, &[]);
    for src in [typed, &inferred] {
        change(src, 11, "let _ = &child; child = (", &[("E0381", 11, 10)]);
        change(src, 13, ", { let _ = &r; }).0;", &[("E0502", 13, 12)]);
    }
    for op in ["&*child", "&mut *child"] {
        let line = format!("let _ = {op}; child = (");
        change(typed, 11, &line, &[("E0381", 11, 10)]);
        change(&inferred, 11, &line, &[("E0282", 10, 11)]);
    }
}

#[test]
fn a_write_through_a_pointer_waits_for_its_input() {
    let src = include_str!("../18/last_write.rs");
    expect(
        "18/last_write",
        &[
            (10, "price", NEITHER, false),
            (10, "old", SHARED, false),
            (11, "price", NEITHER, false),
            (11, "old", SHARED, false),
            (10, "r", SHARED, false),
            (12, "price", BOTH, false),
            (12, "old", NEITHER, false),
            (18, "book", NEITHER, false),
            (18, "old", SHARED, false),
            (19, "book", NEITHER, false),
            (19, "old", SHARED, false),
            (18, "r", SHARED, false),
            (20, "book", BOTH, false),
            (20, "old", NEITHER, false),
            (26, "price", NEITHER, false),
            (26, "old", SHARED, false),
            (27, "price", NEITHER, false),
            (27, "old", SHARED, false),
            (26, "r", SHARED, false),
            (28, "price", BOTH, false),
            (28, "old", NEITHER, false),
            (33, "r", NEITHER, false),
            (34, "r", NEITHER, false),
            (33, "child", SHARED, false),
            (35, "r", SHARED, false),
            (40, "price", BOTH, false),
            (46, "price", SHARED, false),
            (47, "price", BOTH, false),
            (53, "price", NEITHER, false),
            (54, "price", BOTH, false),
        ],
    );

    // A Copy target, a replacing destruction and a compound update.
    for (i, (row, name, code)) in [
        (10, "price", "E0506"),
        (18, "book", "E0506"),
        (26, "price", "E0503"),
    ]
    .into_iter()
    .enumerate()
    {
        let arg = |place: &str| format!("{{ let _ = &{place}; {} }}", i + 1);
        let pos = row as u64;
        change(src, row, &arg(name), &[("E0502", pos, pos - 3)]);
        change(src, row, &arg("old"), &[]);
        change(src, row, &arg("r"), &[]);
        change(src, row + 2, &format!("let _ = &mut {name}; }}"), &[]);
        change(src, row + 2, "let _ = &old; }", &[(code, pos - 1, pos + 2)]);
    }

    // A child still excludes a shared use of its parent.
    change(src, 33, "{ let _ = &r; 4 }", &[("E0502", 33, 31)]);
    change(src, 35, "let _ = &r; }", &[]);
    // Here the copy is complete above the outer parenthesis.
    change(src, 40, ", { let _ = &mut price; }).0;", &[]);

    // One pair encloses the base, the other the finished copy.
    // Both continuations still need the value of the base.
    change(src, 46, ", { let _ = &price; }).0", &[]);
    change(
        src,
        46,
        ", { let _ = &mut price; }).0",
        &[("E0502", 46, 44)],
    );
    change(src, 47, ", { let _ = &mut price; }).0;", &[]);
    change(src, 53, ", { let _ = &price; }).0", &[("E0502", 53, 51)]);
    change(
        src,
        53,
        ", { let _ = &mut price; }).0",
        &[("E0499", 53, 51)],
    );
    change(src, 54, ", { let _ = &mut price; }).0;", &[]);
}

#[test]
fn formatting_reads_the_pointer_and_a_method_reserves_the_value() {
    let src = include_str!("../19/last_pointer.rs");
    expect(
        "19/last_pointer",
        &[
            (8, "r", SHARED, false),
            (8, "old", SHARED, true),
            (10, "r", SHARED, false),
            (10, "old", NEITHER, false),
            (15, "pages", SHARED, false),
            (15, "view", SHARED, false),
            (17, "pages", BOTH, false),
            (17, "view", NEITHER, false),
            (23, "book", SHARED, false),
            (23, "old", SHARED, false),
            (25, "book", BOTH, false),
            (25, "old", NEITHER, false),
        ],
    );

    change(src, 8, "{ let _ = &old; day }", &[("E0502", 7, 8)]);
    change(src, 8, "{ let _ = &r; day }", &[]);
    change(src, 8, "{ let _ = &mut *r; day }", &[("E0502", 8, 7)]);
    change(src, 10, "let _ = &mut *r; }", &[]);
    change(src, 10, "let _ = &old; }", &[("E0502", 7, 10)]);

    change(src, 15, "{ let _ = &view; view.len() }", &[]);
    change(src, 15, "{ let _ = &pages; view.len() }", &[]);
    change(src, 17, ", { let _ = &mut pages; }).0;", &[]);
    change(src, 17, ", { let _ = &view; }).0;", &[("E0502", 14, 17)]);

    change(src, 23, "{ let _ = &old; '!' }", &[]);
    change(src, 23, "{ let _ = &mut book; '!' }", &[("E0499", 23, 22)]);
    change(src, 25, ", { let _ = &mut book; }).0;", &[]);
    change(src, 25, ", { let _ = &old; }).0;", &[("E0502", 22, 25)]);
}

#[test]
fn the_new_title_arrives_after_the_last_argument() {
    use super::{at, calls, center};
    let src = include_str!("../93/replace_a_title.rs");
    let page = draw("93/replace_a_title");
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let y = last_tracks(&code);
    for (row, name, from, to, triangle) in [
        (5, "other", "other", "choose", false),
        (7, "title", "choose", "title", true),
        (14, "title", "String::from", "title", true),
        (23, "extra", "extra", "add", false),
        (25, "pages", "r", "pages", false),
    ] {
        let line = row.to_string();
        let dot = marks(&doc, "dot").find(|&d| at(d, &line, name)).unwrap();
        let arrow = marks(&doc, "arrow").find(|&a| at(a, &line, from)).unwrap();
        assert_eq!(arrow.attribute("data-rv-to-label"), Some(to));
        assert_eq!(calls::height(arrow), center(dot));
        assert_eq!(center(dot), y[row]);
        assert_eq!(dot.has_attribute("data-rv-drop"), triangle);
    }

    expect(
        "93/replace_a_title",
        &[
            (6, "other", NEITHER, false),
            (6, "title", BOTH, false),
            (13, "title", BOTH, false),
            (24, "pages", NEITHER, false),
            (24, "old", SHARED, false),
            (26, "pages", BOTH, false),
            (26, "old", NEITHER, false),
        ],
    );
    change(src, 6, "title.len(),", &[]);
    change(src, 6, "other.len(),", &[("E0382", 6, 5)]);
    change(src, 13, "title.as_str(),", &[]);
    change(src, 24, "*old,", &[]);
    change(src, 24, "pages,", &[("E0503", 24, 20)]);
    change(src, 26, "let total = *old;", &[("E0506", 22, 26)]);
}
