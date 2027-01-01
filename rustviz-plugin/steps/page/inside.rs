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
            (6, "r", SHARED, true),
            (13, "r", SHARED, true),
            (19, "r", SHARED, false),
            (27, "price", BOTH, true),
            (27, "old", SHARED, true),
            (29, "price", BOTH, false),
            (29, "old", NEITHER, false),
            (34, "price", BOTH, false),
            (34, "old", NEITHER, true),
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
