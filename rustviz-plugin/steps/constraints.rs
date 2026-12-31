//! Lifetime assumptions at entry and lifetime obligations at a call
//! are checked even when no argument borrows a local owner.
use super::*;

fn example(case: &str) -> Vec<Value> {
    let rows = checked(case);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert_eq!(
            r["written"]["Ok"]["interfaces"],
            r["lowered"]["Ok"]["interfaces"]
        );
    }
    rows
}

#[test]
fn passing_a_literal_directly_needs_a_region_and_no_saved_local() {
    let rows = example("35/literals");
    for (r, calls) in [(&rows[2], vec![1, 3, 7]), (&rows[3], vec![1])] {
        let proof = &r["proof"]["Ok"]["loans"];
        let mut seen = std::collections::BTreeSet::new();
        let inputs = proof["formals"].as_array().unwrap();
        assert_eq!(inputs.len(), calls.len());
        for (input, k) in inputs.iter().zip(calls) {
            assert_eq!(input["call"], k);
            assert_eq!(input["region"], 0);
            assert!(input.get("local").is_none());
            assert!(seen.insert(input["literal"].as_u64().unwrap()));
            let event = &r["values"]["Ok"]["events"][k];
            assert_eq!(event["args"], json!(["Constant"]));
            assert!(event.get("requires").is_none());
        }
    }
    assert_eq!(
        rows[2]["values"]["Ok"]["shared"]["results"],
        json!({"1":[],"3":[]})
    );
    assert_eq!(rows[3]["proof"]["Ok"]["loans"]["promise"][1], 0);
}

#[test]
fn the_required_borrow_can_be_the_second_argument_even_when_the_first_is_returned() {
    let rows = example("35/first_or_second");
    let h = &rows[1]["values"]["Ok"];
    let proof = &rows[1]["proof"]["Ok"]["loans"];
    assert_eq!(h["events"][5]["requires"][0]["position"], 1);
    assert_eq!(h["shared"]["results"], json!({"3":[1],"5":[1]}));
    assert_eq!(proof["formals"][1]["region"], 0);
    assert!(proof["formals"][1]["literal"].is_number());
    assert_eq!(
        proof["formals"][2]["region"],
        proof["instances"][1]["result"]
    );
    let src = include_str!("35/first_or_second.rs");
    check_edit(
        src,
        h,
        11,
        0,
        "exclusive",
        "let _ = &mut b;",
        &[("E0502", 11, 10)],
    );
    check_edit(src, h, 12, 0, "exclusive", "let _ = &mut b;", &[]);
}

#[test]
fn static_outlives_each_instance_but_the_reverse_is_a_requirement() {
    let rows = example("35/static_bounds");
    let h = &rows[4]["values"]["Ok"];
    assert_eq!(
        h["shared"]["results"],
        json!({"1":[],"3":[],"6":[4],"11":[9]})
    );
    let apps = rows[4]["proof"]["Ok"]["loans"]["instances"]
        .as_array()
        .unwrap();
    assert_eq!(apps.len(), 4);
    for (i, app) in apps.iter().enumerate() {
        assert_eq!(app.get("annotation").is_some(), i != 3);
        let v = &app["early"][0];
        if i == 1 {
            assert_eq!(app["outlives"], json!([[v, 0]]));
            assert_eq!(app["result"], 0);
        } else {
            assert_eq!(app["outlives"], json!([[0, v]]));
            assert_eq!(app["result"], *v);
        }
    }
    let src = include_str!("35/static_bounds.rs");
    check_edit(src, h, 17, 0, "assign", "x=0;", &[("E0506", 17, 16)]);
    check_edit(src, h, 19, 0, "assign", "x=0;", &[("E0506", 19, 17)]);
    check_edit(src, h, 20, 0, "assign", "x=0;", &[]);
}

#[test]
fn no_references_can_still_mean_two_distinct_lifetimes() {
    let rows = example("35/ground_bounds");
    for row in &rows[..2] {
        assert_eq!(row["proof"]["Ok"]["loans"]["assumptions"], json!([[1, 2]]));
    }
    for (i, n) in [(2, 2), (3, 1)] {
        let loans = &rows[i]["proof"]["Ok"]["loans"];
        assert!(loans.get("formals").is_none());
        let apps = loans["instances"].as_array().unwrap();
        assert_eq!(apps.len(), n);
        for (j, app) in apps.iter().enumerate() {
            assert_eq!(app["outlives"], json!([app["early"]]));
            assert_eq!(app.get("annotation").is_some(), j == 1);
            assert!(app["result"].is_null());
        }
    }
}

fn from_text(source: &str) -> Vec<Value> {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("obligations.rs");
    std::fs::write(&file, source).unwrap();
    let rows = trace_path("checked", "obligations", &file);
    for r in &rows {
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    rows
}

#[test]
fn the_direct_edge_also_matters_on_its_own_and_inside_another_call() {
    let rows = from_text(
        r#"
#![allow(unused,mismatched_lifetime_syntaxes)]
fn f(x:&'static str)->&str{x}
fn take(x:&'static str){}
fn discard(){f("");}
fn alone(){take("");}
fn nested(){take(f(""));}
"#,
    );
    for r in &rows[2..] {
        let loans = &r["proof"]["Ok"]["loans"];
        assert!(loans["formals"][0]["literal"].is_number());
        assert_eq!(loans["formals"][0]["region"], 0);
    }
    assert_eq!(
        rows[4]["proof"]["Ok"]["loans"]["instances"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn a_projection_cannot_hide_a_lifetime_argument() {
    let rows = membership(
        "open_qualifier",
        r#"
#![allow(unused)]
struct S;
trait T { type A; }
impl T for &S { type A = S; }
type Pick<'a> = <&'a S as T>::A;
impl S {fn f<'a: 'a>(x:&'a u8)->&'a u8{x}}
fn path(x:u8){ let r= <<&S as T>::A>::f(&x); }
fn hidden(x:u8){ let r= Pick::f(&x); }
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("S::f", "Inside"),
            ("path", "Outside"),
            ("hidden", "Outside")
        ]
    );
}

#[test]
fn three_qualifiers_resolve_to_one_inherent_function() {
    let rows = from_text(
        r#"
#![allow(unused)]
struct S;
trait T { type A; }
impl T for S { type A = S; }
type Direct = S;
type Projected = <S as T>::A;
impl S {
    fn f<'a: 'b, 'b>(x: &'a u8, y: &'b u8) -> &'b u8 { x }
}

fn associated(x: u8, y: u8) {
    let r = <<S as T>::A>::f(&x, &y);
    let q = r;
}

fn alias(x: u8, y: u8) {
    let r = Projected::f(&x, &y);
    let q = r;
}

fn direct(x: u8, y: u8) {
    let r = Direct::f(&x, &y);
    let q = r;
}
"#,
    );
    for r in &rows[1..] {
        let app = &r["proof"]["Ok"]["loans"]["instances"][0];
        assert_eq!(app["outlives"], json!([app["early"]]));
        assert_eq!(app["annotation"].as_array().unwrap().len(), 2);
        assert_eq!(r["values"]["Ok"]["shared"]["results"], json!({"5":[2,3]}));
    }
}
