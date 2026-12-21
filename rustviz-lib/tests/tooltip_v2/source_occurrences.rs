//! Match a written occurrence to the corresponding timeline header.
use super::review_paths::at;
fn same(source: &str, uses: &[(usize, &str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(dir.path(), "occurrences", source, true);
    let timeline = roxmltree::Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    for &(line, name, header) in uses {
        let row = at(&code, &format!("code:L{line}"));
        let hash = at(&timeline, header).attribute("data-hash").unwrap();
        let found = row
            .children()
            .filter(|n| n.is_element() && n.text() == Some(name))
            .map(|n| n.attribute("data-hash").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(found, [hash], "{name} on L{line}");
        assert!(row
            .children()
            .filter(|n| n.is_element())
            .all(|n| n.children().all(|v| !v.is_element())));
    }
}

#[test]
fn static_reads_resolve_to_the_defining_item() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/x09_static_item.rs"),
        &[(4, "GREETING", "hdr:GREETING@b3_p0")],
    )
}

#[test]
fn mutable_for_element() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c8_05_vec_for_mut.rs"),
        &[(3, "i", "hdr:i"), (4, "i", "hdr:i")],
    )
}

#[test]
fn each_written_for_pattern_binding() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c4_07_first_word_loop.rs"),
        &[(3, "i", "hdr:i"), (3, "item", "hdr:item")],
    )
}

#[test]
fn further_slice_bound() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c4_09_first_word_str.rs"),
        &[(5, "i", "hdr:i")],
    )
}

#[test]
fn functional_update_base() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c5_04_struct_update.rs"),
        &[(15, "user1", "hdr:user1")],
    )
}

#[test]
fn written_debug_operands() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c5_12_dbg_macro.rs"),
        &[(10, "scale", "hdr:scale"), (13, "rect1", "hdr:rect1")],
    )
}

#[test]
fn separate_method_receivers() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/x15_question_in_main_style.rs"),
        &[(4, "a", "hdr:a"), (5, "b", "hdr:b")],
    )
}

#[test]
fn question_input() {
    same(
        "fn f(input: Option<u32>) -> Option<u32> {\n    let n = input?;\n    Some(n + 1)\n}\n",
        &[(2, "input", "hdr:input")],
    )
}

#[test]
fn explicit_deref_read() {
    same(
        include_str!("../../../rustviz-plugin/tests/field_read_through_ref.rs"),
        &[(62, "x", "hdr:p.x")],
    );
}
#[test]
fn explicit_deref_write() {
    same(
        include_str!("../../../rustviz-plugin/tests/field_write_through_ref.rs"),
        &[(39, "x", "hdr:p.x")],
    );
}
#[test]
fn explicit_deref_shared_field() {
    same(
        include_str!("../../../rustviz-plugin/tests/borrow_stored_through_local_ref.rs"),
        &[(28, "r", "hdr:ri.r")],
    );
}
#[test]
fn explicit_deref_nested() {
    same(
        include_str!("../../../rustviz-plugin/tests/p4_reference_segments.rs"),
        &[(14, "right", "hdr:held@b8_p0.right")],
    );
}
#[test]
fn explicit_deref_reborrow() {
    same(
        include_str!("../../../rustviz-plugin/tests/ref_write_through_local_mut_ref_1361.rs"),
        &[(24, "r", "hdr:rh@b11_p1.r")],
    );
}
