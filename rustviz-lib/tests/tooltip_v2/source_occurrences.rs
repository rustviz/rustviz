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

#[test]
fn exact_type_arguments_on_a_call_without_operands() {
    let src = "fn require<T>() {}\nfn f(s: String) {\n    require::<Box<&'static [u8]>>();\n    require::<std::sync::Arc<u8>>();\n    drop(s);\n}\n";
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(dir.path(), "type_arguments", src, true);
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    for (line, text) in src.lines().enumerate().skip(2).take(2) {
        let row = at(&code, &format!("code:L{}", line + 1));
        let written = row
            .children()
            .skip(2)
            .filter_map(|n| n.text())
            .collect::<String>();
        assert_eq!(written, format!("{text} "));
        let call = row
            .children()
            .find(|n| n.attribute("class") == Some("fn"))
            .unwrap();
        assert_eq!(call.text(), Some("require"));
        assert!(call.attribute("hash").is_some());
    }
}

#[test]
fn implicit_pair_keeps_its_two_colours() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c4_01_clone.rs"),
        &[(4, "s1", "hdr:s1"), (4, "s2", "hdr:s2")],
    )
}

#[test]
fn implicit_match_binding_uses_the_inner_column() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c8_03_vec_get_match.rs"),
        &[(3, "third", "hdr:third"), (4, "third", "hdr:third")],
    );
    let dir = tempfile::tempdir().unwrap();
    let (panels, _) = super::render_panels(
        dir.path(),
        "capture_shadow",
        include_str!("../../../rustviz-plugin/tests/book/c8_03_vec_get_match.rs"),
        true,
    );
    let timeline = roxmltree::Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    let code = roxmltree::Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    let row = at(&code, "code:L5");
    let inner = at(&timeline, "hdr:third₂").attribute("data-hash").unwrap();
    let found = row
        .children()
        .filter(|n| n.is_element() && n.text() == Some("third"))
        .map(|n| n.attribute("data-hash").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(found, [inner, inner]);
}

#[test]
fn implicit_debug_uses_inside_and_outside_the_closure() {
    same(
        include_str!("../../../rustviz-plugin/tests/book/c13_12_closure_borrow_then_use.rs"),
        &[
            (3, "list", "hdr:list"),
            (4, "list", "hdr:list"),
            (6, "list", "hdr:list"),
        ],
    )
}

#[test]
fn implicit_capture_skips_escaped_braces_and_explicit_field_names() {
    same(
        r##"fn f(word: String) {
    println!(r#"λ {{word}} {word:?}"#);
    println!("\"{word}\"");
    let alias = word;
    println!("{word}", word = alias);
}
"##,
        &[
            (2, "word", "hdr:word"),
            (3, "word", "hdr:word"),
            (5, "alias", "hdr:alias"),
        ],
    )
}

#[test]
fn same_local_in_a_check_only_arm() {
    same(
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_987.rs"),
        &[
            (30, "y", "hdr:y"),
            (33, "y", "hdr:y"),
            (35, "y", "hdr:y"),
            (35, "s2", "hdr:s2"),
            (37, "y", "hdr:y"),
        ],
    )
}
