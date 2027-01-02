//! A view through a mutable parameter has a dated shared loan.
//! Dereferencing a local pointer also retains its earlier loan.
use super::*;

#[test]
fn returning_a_view_preserves_the_loan_of_the_parameter() {
    for (case, name, slot) in [
        ("76/borrow_the_entry", "lend", 1),
        ("76/send_a_range", "send", 0),
        ("76/whole_or_trimmed", "whole", 0),
        ("76/whole_or_trimmed", "trimmed", 0),
    ] {
        let rows = checked(case);
        let row = rows.iter().find(|r| r["name"] == name).unwrap();
        let h = &row["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        let shared = &h["shared"];
        let k = shared["returned"].as_u64().unwrap() as usize;
        let call = events.last().unwrap()["input"]["From"].as_u64().unwrap() as usize;
        assert_eq!(events[k]["source"]["slot"], slot);
        assert_eq!(events[k]["access"], json!({"kind":"Shared","through":true}));
        assert_eq!(events[call]["args"][0]["From"], k);
        assert_eq!(shared["results"][call.to_string()], json!([k]));
        assert!(shared.get("ends").is_none());
        let proof = &row["proof"]["Ok"]["loans"];
        assert_eq!(
            one_definition(&proof["flows"][(slot + 1).to_string()])[0],
            proof["promise"][1]
        );
        assert_eq!(
            proof["formals"][0]["region"],
            proof["instances"][0]["result"]
        );
    }
}

#[test]
fn a_shared_result_can_still_require_a_mutable_argument() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("from_mut.rs");
    std::fs::write(
        &path,
        r#"#![allow(unused)]
fn first(v:&mut Vec<i32>)->&i32 { &v[0] }
fn call(mut v:Vec<i32>) {
    let x = first(&mut v);
    println!("{x}");
}
fn saved(p:&mut String)->&str { let view = p.trim(); view }
fn shorter<'a:'b,'b>(p:&'a mut String)->&'b str { p.trim() }
fn two<'a>(p:&'a mut String,q:&'a String)->&'a str { p.trim() }
fn forward(p:&mut String)->&String { p }
fn nested(p:&mut String)->&str { p[..1].trim() }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "from_mut", &path);
    assert_eq!(
        ledger(&rows),
        [
            ("first", "Inside"),
            ("call", "Inside"),
            ("saved", "Inside"),
            ("shorter", "Inside"),
            ("two", "Inside"),
            ("forward", "Inside"),
            ("nested", "Inside")
        ]
    );
    let call = &rows[1]["values"]["Ok"];
    assert_eq!(call["events"][1]["access"]["kind"], "Mutable");
    assert_eq!(call["shared"]["results"]["3"], json!([1]));
    let saved = &rows[2]["values"]["Ok"]["shared"];
    assert_eq!(saved["returned"], 1);
    assert!(saved.get("ends").is_none());
    let page = output("page", "from_mut", &path);
    for i in 0..7 {
        assert_eq!(page["inventory"][i]["drawn"], true);
    }
}

#[test]
fn a_later_push_conflicts_only_if_the_view_is_used_again() {
    let bodies = checked("76/item_then_push");
    let h = &bodies[0]["values"]["Ok"];
    assert_eq!(
        h["events"][1]["access"],
        json!({"kind":"Shared","through":true})
    );
    assert_eq!(h["shared"]["results"], json!({"3":[1]}));
    assert_eq!(h["shared"]["ends"][0]["after"], 7);
    let src = include_str!("76/item_then_push.rs");
    check_edit(src, h, 6, 0, "through.read", "let n = items.len();", &[]);
    check_edit(
        src,
        h,
        6,
        0,
        "through.write",
        "items.push(2);",
        &[("E0502", 6, 5)],
    );
    check_edit(src, h, 7, 0, "through.write", "items.push(2);", &[]);
    check_edit(src, h, 8, 1, "read", "let n = first;", &[("E0502", 7, 5)]);
}

#[test]
fn the_result_can_keep_a_parent_that_was_never_a_call_argument() {
    let bodies = checked("76/through_a_name");
    let h = &bodies[1]["values"]["Ok"];
    assert_eq!(h["shared"]["loans"]["4"]["parent"], 1);
    assert_eq!(h["shared"]["results"], json!({"6":[4]}));
    assert_eq!(
        h["shared"]["references"]["7"]["conflicts"],
        json!([[1,{"Reservation":12}]])
    );
    for e in &h["shared"]["ends"].as_array().unwrap()[..2] {
        assert_eq!(e["after"], 10);
    }
    let src = include_str!("76/through_a_name.rs");
    check_edit(
        src,
        h,
        15,
        0,
        "exclusive",
        "scores.push(2);",
        &[("E0499", 15, 13)],
    );
    check_edit(src, h, 16, 0, "exclusive", "scores.push(2);", &[]);
    check_edit(
        src,
        h,
        17,
        2,
        "read",
        "let n = first;",
        &[("E0499", 16, 13)],
    );
}

#[test]
fn only_the_fresh_reborrow_becomes_a_new_argument_loan() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("views.rs");
    std::fs::write(
        &path,
        r#"#![allow(unused)]
fn copied(v: &mut Vec<i32>) {
    let n = v[0];
    v.push(n);
}
fn copied_again(mut items: Vec<i32>) {
    let v = &mut items;
    let n = v[0];
    items.push(n);
}
fn unused(p: &mut String) {
    p.trim();
    p.push('!');
}
fn ignored(p: &mut Vec<i32>) {
    &p[0];
    p.push(2);
}
fn read(x: &i32) -> &i32 { x }
fn pass(p: &mut i32) {
    let q = &mut *p;
    let n = read(&*q);
    println!("{n}");
    *p = 1;
}
fn later(p: &mut i32) {
    let b = &*p;
    let n = read(b);
    println!("{n}");
    *p = 1;
}
fn either<'a>(a: &'a i32, b: &'a i32) -> &'a i32 { a }
fn together(mut x: i32) {
    let p = &mut x;
    let n = either(&*p, &*p);
    println!("{n}");
    x += 1;
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "views", &path);
    assert_eq!(
        ledger(&rows),
        [
            ("copied", "Inside"),
            ("copied_again", "Inside"),
            ("unused", "Inside"),
            ("ignored", "Outside"),
            ("read", "Inside"),
            ("pass", "Inside"),
            ("later", "Inside"),
            ("either", "Inside"),
            ("together", "Inside")
        ]
    );
    assert_eq!(
        rows[6]["values"]["Ok"]["shared"]["results"]
            .as_object()
            .unwrap()
            .values()
            .next(),
        Some(&json!([1]))
    );
    // Both positions require a shared loan of their own but the
    // parent can have just one first conflict.
    let g = &rows[8]["values"]["Ok"]["shared"];
    let required = g["results"]
        .as_object()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(required.len(), 2);
    let page = output("page", "views", &path);
    let svg = page["timeline_panel"].as_str().unwrap();
    assert!(svg.contains("this immutable borrow of what v points to ends here"));
    assert!(svg.contains("this mutable borrow of items ends here"));
    assert!(svg.contains("using n keeps what p points to borrowed"));
    assert!(svg.contains("By read’s signature, using n keeps what q points to borrowed."));
    assert!(svg.contains("By read’s signature, using n keeps what p points to borrowed mutably."));
    assert_eq!(
        page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["drawn"] == true)
            .count(),
        8
    );
}
