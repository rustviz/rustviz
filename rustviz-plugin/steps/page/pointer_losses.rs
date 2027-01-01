//! The input required by a call and the pointer used in a later
//! reborrow can be the subjects of two different conflicts.
use super::super::{check_edit, checked};
use super::*;

#[test]
fn the_print_uses_e_after_the_last_write_through_f() {
    let p = draw("64/print_pointer");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let loss = marks(&d, "line").find(|n| at(*n, "11", "f")).unwrap();
    assert_eq!(
        loss.attribute("data-tooltip-text"),
        Some("e was borrowed immutably on L11, so you can’t use f.")
    );
    assert_eq!(
        details(loss)["pieces"],
        json!([[[9, 8, 9]], [[8, 8, 9]], [[9, 18, 19]], [[11, 15, 16]]])
    );
    let rows = checked("64/print_pointer");
    let h = &rows[1]["values"]["Ok"];
    let src = include_str!("../64/print_pointer.rs");
    for row in [11, 12] {
        let error = if row == 12 {
            &[("E0502", 11, 9)][..]
        } else {
            &[]
        };
        check_edit(src, h, row, 2, "through.write", "f.push_str(\"y\");", error);
    }
}

#[test]
fn a_join_can_name_the_original_input_and_an_intermediate_pointer() {
    let p = draw("64/which_borrow");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let loss = marks(&d, "line").find(|n| at(*n, "15", "f")).unwrap();
    assert_eq!(loss.attribute("data-rv-ways"), Some("3"));
    assert_eq!(loss.attribute("data-tooltip-text"),Some(concat!("e may have been borrowed immutably on L12, or a may have been borrowed mutably on L14, ",
        "so you can’t use f. By view’s signature, using f would keep a borrowed.")));
    assert_eq!(
        details(loss)["pieces"],
        json!([
            [[9, 8, 9]],
            [[8, 8, 9]],
            [[9, 18, 19]],
            [[12, 19, 20]],
            [[8, 12, 16]],
            [[7, 14, 15]],
            [[8, 22, 23]],
            [[14, 8, 9]]
        ])
    );
    let rows = checked("64/which_borrow");
    let paths = rows[1]["values"]["Ok"].as_array().unwrap();
    let src = include_str!("../64/which_borrow.rs");
    let change = "f.push_str(\"y\");";
    for (visit, (before, code, from)) in paths.iter().zip([(12, "E0502", 9), (14, "E0499", 8)]) {
        let h = &visit["value"];
        check_edit(src, h, before, 3, "through.write", change, &[]);
        check_edit(
            src,
            h,
            before + 1,
            3,
            "through.write",
            change,
            &[(code, before, from)],
        );
        check_edit(
            src,
            h,
            16,
            3,
            "through.write",
            change,
            &[("E0502", 12, 9), ("E0499", 14, 8)],
        );
    }
}
