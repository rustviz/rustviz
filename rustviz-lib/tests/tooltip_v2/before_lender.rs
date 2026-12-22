//! The guard destructor runs on the return path before its lender's drop.
use super::{brief_conditions::edit, render_source, replay, review_paths::at, Document};

fn ordered(wrapper: &str, condition: &str, object: &str, head: &str) {
    let src = format!(
        r#"use std::cell::RefCell;
fn run(a: bool, b: bool, v: {wrapper}) {{
    let mut w = v.borrow_mut();
    w.push('!');
    if {condition} {{
        return;
    }} else {{
        drop(w);
    }}
    v.borrow_mut().clear();
}}
"#
    );
    edit(&src, "return;", "drop(v); drop(w); return;", Some("E0505"));
    edit(&src, "return;", "drop(w); drop(v); return;", None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "before_lender", &src, false);
    let doc = Document::parse(&svg).unwrap();
    let id = "v@L6:dot:static_reacquire+owner_go_out_of_scope";
    let m = at(&doc, id);
    let (explain, brief) = match wrapper {
        "std::rc::Rc<RefCell<String>>" => ("Its Rc is dropped.", "Rc dropped."),
        _ => ("Its resource is dropped.", "Resource dropped."),
    };
    for (style, tail) in [(replay::TEXT, explain), (replay::BRIEF, brief)] {
        let expected=format!("{head}the immutable borrow of {object} ends when w is dropped. Then v goes out of scope. {tail}");
        assert_eq!(m.attribute(style), Some(expected.as_str()), "{src}");
    }
    let rows = audit["records"].as_array().unwrap();
    let pair: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, q)| q["mark"] == id)
        .collect();
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0].1["fact"]["kind"], "End");
    assert_eq!(pair[1].1["fact"]["kind"], "Drop");
    for (i, p) in pair {
        assert_eq!(p["drop_sequence"]["holder"]["name"], "w");
        assert_eq!(p["drop_sequence"]["owner"]["name"], "v");
        for key in ["earlier", "later", "next", "holder", "exit", "owner"] {
            let mut bad = rows.clone();
            bad[i]["drop_sequence"][key] = serde_json::Value::Null;
            assert_eq!(
                replay::audit(&doc, &svg, &bad, &bad),
                Err("different destructor order")
            );
        }
    }
}

#[test]
fn the_refmut_drops_before_the_owner_on_return() {
    ordered("RefCell<String>", "!b", "v", "When b is false, ");
    ordered(
        "std::rc::Rc<RefCell<String>>",
        "a != b",
        "v",
        "When a != b, ",
    );
}

#[test]
fn name_the_borrowed_contents_when_a_box_owns_the_cell() {
    ordered("Box<RefCell<String>>", "a", "*v", "When a is true, ");
}

#[test]
fn two_return_edges_share_a_destructor_order() {
    ordered(
        "Box<RefCell<String>>",
        "b || a",
        "*v",
        "On the return at L6, ",
    );
}
