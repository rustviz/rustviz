//! A shared reference to a String can supply a string slice without
//! a new written call, a second owner or a different lifetime demand.
use super::*;

// Join the recorded compiler input and output at the implicit call.
// Neither its location nor the fresh variable may name another call.
fn conversions(row: &Value, suppliers: &[usize]) {
    let h = &row["values"]["Ok"];
    assert_eq!(h["shared"]["slices"], json!(suppliers));
    let p = &row["proof"]["Ok"]["loans"];
    let slices = p["slices"].as_object().unwrap();
    assert_eq!(slices.len(), suppliers.len());
    let mut lifetimes = std::collections::BTreeSet::new();
    let mut locations = std::collections::BTreeSet::new();
    for k in suppliers {
        let s = &slices[&k.to_string()];
        let input = one_definition(&p["flows"][s["input"].to_string()]);
        let output = one_definition(&p["flows"][s["output"].to_string()])
            .as_array()
            .unwrap();
        assert_eq!(output.len(), 3);
        assert_eq!(input.as_array().unwrap().last().unwrap(), &output[0]);
        let lifetime = output[1].as_u64().unwrap();
        assert_ne!(lifetime, 0);
        assert!(lifetimes.insert(lifetime));
        let location: [usize; 2] = serde_json::from_value(s["at"].clone()).unwrap();
        assert!(locations.insert(location));
        for app in p["instances"].as_array().into_iter().flatten() {
            assert_ne!(app["at"], s["at"]);
            assert_ne!(app["result"], output[1]);
        }
        assert!(p["formals"]
            .as_array()
            .into_iter()
            .flatten()
            .all(|a| a["region"] != output[1]));
    }
}

#[test]
fn both_strings_in_the_second_book_call_stay_borrowed_until_the_print() {
    let file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/book/c10_07_longest_inner_scope.rs");
    let rows = trace_path("checked", "c10_07_longest_inner_scope", &file);
    assert_eq!(ledger(&rows), [("longest", "Inside"), ("main", "Inside")]);
    conversions(&rows[1], &[4, 5]);
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"7":[4,5]}));
    assert_eq!(h["events"][7]["args"], json!([{"From":4},{"From":5}]));
    assert_eq!(ops(h)[11], ("Complete", 10));
    let src = std::fs::read_to_string(file).unwrap();
    for (slot, name) in ["string1", "string2"].iter().enumerate() {
        assert_eq!(h["shared"]["ends"][slot]["after"], 11);
        let edit = format!("let old = {name};");
        check_edit(&src, h, 10, slot, "take", &edit, &[("E0505", 10, 9)]);
        check_edit(&src, h, 11, slot, "take", &edit, &[]);
    }
}

#[test]
fn the_two_dereferences_preserve_two_separate_guards() {
    let rows = checked("34/coerced_inputs");
    conversions(&rows[1], &[2, 3]);
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"5":[2,3]}));
    let src = include_str!("34/coerced_inputs.rs");
    for (slot, name) in ["x", "y"].iter().enumerate() {
        let edit = format!("let probe=&mut {name};");
        check_edit(src, h, 9, slot, "exclusive", &edit, &[("E0502", 9, 8)]);
        check_edit(src, h, 10, slot, "exclusive", &edit, &[("E0502", 10, 8)]);
        check_edit(src, h, 11, slot, "exclusive", &edit, &[]);
    }
    check_edit(src, h, 12, 3, "read", "q;", &[("E0505", 11, 8)]);
}

#[test]
fn a_call_result_can_be_converted_now_or_after_its_receipt() {
    let rows = checked("34/after_call");
    conversions(&rows[1], &[3]);
    conversions(&rows[2], &[6]);
    for r in &rows[1..] {
        let h = &r["values"]["Ok"];
        assert_eq!(h["events"][3]["result"], json!({"Shared":"String"}));
        assert_eq!(h["shared"]["results"], json!({"3":[1]}));
        for k in ["4", "7"] {
            assert_eq!(h["shared"]["references"][k]["origin"], json!({"Result":3}));
        }
    }
    let src = include_str!("34/after_call.rs");
    let a = &rows[1]["values"]["Ok"];
    assert_eq!(a["shared"]["ends"][0]["after"], 8);
    check_edit(
        src,
        a,
        7,
        0,
        "exclusive",
        "let probe=&mut s;",
        &[("E0502", 7, 6)],
    );
    check_edit(src, a, 8, 0, "exclusive", "let probe=&mut s;", &[]);
    check_edit(src, a, 9, 2, "read", "q;", &[("E0506", 8, 6)]);
    let b = &rows[2]["values"]["Ok"];
    assert_eq!(b["shared"]["ends"][0]["after"], 10);
    check_edit(
        src,
        b,
        14,
        0,
        "exclusive",
        "let probe=&mut s;",
        &[("E0502", 14, 12)],
    );
    check_edit(src, b, 15, 0, "exclusive", "let probe=&mut s;", &[]);
    check_edit(src, b, 16, 2, "read", "z;", &[("E0505", 15, 12)]);
}

#[test]
fn the_first_argument_waits_and_a_direct_slice_can_be_copied() {
    let rows = checked("34/first");
    let src = include_str!("34/first.rs");
    conversions(&rows[2], &[1]);
    conversions(&rows[3], &[1]);
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["shared"]["ends"][0]["after"], 8);
    assert_eq!(ops(h)[8], ("Complete", 10));
    check_edit(
        src,
        h,
        9,
        0,
        "exclusive",
        "let probe=&mut s;",
        &[("E0502", 9, 7)],
    );
    check_edit(src, h, 11, 0, "exclusive", "let probe=&mut s;", &[]);
    let h = &rows[3]["values"]["Ok"];
    assert_eq!(h["shared"]["references"]["5"]["origin"], json!({"Issue":1}));
    check_edit(
        src,
        h,
        16,
        0,
        "exclusive",
        "let probe=&mut x;",
        &[("E0502", 16, 15)],
    );
    check_edit(src, h, 17, 0, "exclusive", "let probe=&mut x;", &[]);
}

#[test]
fn the_return_promise_and_forwarded_obligations_survive_conversion() {
    let rows = checked("34/str_return");
    conversions(&rows[1], &[1]);
    conversions(&rows[2], &[3]);
    for r in &rows[1..=2] {
        let p = &r["proof"]["Ok"]["loans"];
        assert_eq!(p["promise"][1], 1);
        assert_eq!(
            one_definition(&p["flows"]["0"]).as_array().unwrap().last(),
            Some(&p["promise"][0])
        );
    }
    conversions(&rows[4], &[3, 11]);
    let h = &rows[4]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"3":[1],"5":[1],"13":[8]}));
    for end in h["shared"]["ends"].as_array().unwrap() {
        assert_eq!(end["after"], 18);
    }
}

#[test]
fn the_same_conversion_can_supply_a_store_a_dated_argument_or_a_return() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("conversions.rs");
    let src = r#"#![allow(unused)]
type Text = String;
fn see(s:&str,n:u8){}
fn assign(x:Text){
    let r:&str;
    r=(&x);
}
fn arg(mut x:Text){
    see(&x,{
        let t=9;
        t
    });
    let y=x;
}
fn via(q:&Text)->&str{
    let z:&str=q;
    z
}
fn end(q:&Text)->&str{return q;}
fn drop_it(x:Text){
    see(&x,1);
}
fn together(p:&Text){
    let a:&str=p;
    let b:&str=p;
    let c=p;
}
"#;
    std::fs::write(&file, src).unwrap();
    let r = trace_path("checked", "conversions", &file);
    assert_eq!(r.len(), 7);
    for row in &r {
        assert!(
            row["proof"]["Ok"].is_object(),
            "{} {} {} {}",
            row["name"],
            row["decision"],
            row["proof"]["Err"],
            row["written"]["Err"]
        );
    }
    let store = &r[1]["values"]["Ok"];
    assert_eq!(
        ops(store)[store["shared"]["ends"][0]["after"].as_u64().unwrap() as usize],
        ("Write", 6)
    );
    let wait = &r[2]["values"]["Ok"];
    check_edit(
        src,
        wait,
        10,
        0,
        "exclusive",
        "let probe=&mut x;",
        &[("E0502", 10, 9)],
    );
    check_edit(src, wait, 13, 0, "exclusive", "let probe=&mut x;", &[]);
    conversions(&r[3], &[1]);
    conversions(&r[4], &[1]);
    conversions(&r[6], &[1, 4]);
    let page = output("page", "conversions", &file);
    let text = page["timeline_panel"].as_str().unwrap();
    assert!(text.contains("z is an immutable reference to a string slice."));
    assert!(text.contains("see borrows x immutably as a string slice until it returns."));
}

#[test]
fn a_local_string_cannot_supply_the_library_conversion() {
    let rows = membership(
        "other_string",
        r#"
struct String;
impl std::ops::Deref for String{
    type Target=str;
    fn deref(&self)->&str{"fixed"}
}
fn first(s:&str)->&str{s}
fn indirect(s:String){let z=first(&s);}
fn requirement(s:&String)->&str{s}
fn without_an_owner(){let z=first(&std::string::String::new());}
"#,
    );
    // std::string::String has the real conversion. The statement
    // stores a view of a temporary, which expires before a later use.
    let unused = rows
        .iter()
        .find(|f| f["name"] == "without_an_owner")
        .unwrap();
    assert_eq!(unused["decision"], "Outside");
    assert_eq!(unused["written"]["Err"]["reason"], "Call");
    assert!(unused["lowered"]["Ok"].is_object());
    for name in ["indirect", "requirement"] {
        let r = rows.iter().find(|f| f["name"] == name).unwrap();
        assert_eq!(r["decision"], "Outside", "{r}");
        assert!(
            r["written"]["Err"].is_object() && r["lowered"]["Err"].is_object(),
            "{r}"
        );
    }
}
