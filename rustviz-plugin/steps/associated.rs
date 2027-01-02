//! The namespace adds no receiver. Every written argument is still
//! a normal operand and the qualified name denotes one direct call.
use super::*;

fn example(case: &str) -> Vec<Value> {
    let rows = checked(case);
    assert!(
        rows.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(&rows)
    );
    rows
}

#[test]
fn constructing_p_inside_the_impl_has_the_same_transfers_as_in_plain() {
    let rows = example("33/factory");
    assert_eq!(rows[0]["name"], "P::new");
    assert_eq!(rows[2]["name"], "plain");
    for i in [0, 2] {
        let h = &rows[i]["values"]["Ok"];
        assert_eq!(
            ops(h).iter().map(|o| o.0).collect::<Vec<_>>(),
            ["Enter", "Read", "Build", "Return"]
        );
        assert_eq!(h["events"][1]["mode"], "Copy");
        let build = &h["events"][2];
        assert_eq!(build["shape"]["constructor"], "Struct");
        assert_eq!(build["fields"][0]["element"], json!({"Produced":1}));
        assert_eq!(build["result"]["Whole"]["name"], "P");
        assert_eq!(h["events"][3]["input"], json!({"From":2}));
    }
    let self_call = &rows[1]["values"]["Ok"]["events"][2];
    assert_eq!(self_call["definition"], "P::new");
    let h = &rows[3]["values"]["Ok"];
    for (i, name) in [(2, "P::new"), (5, "plain"), (8, "P::again")] {
        let call = &h["events"][i];
        assert_eq!(call["definition"], name);
        assert_eq!(call["args"], json!([{"From":i-1}]));
        assert_eq!(call["result"], self_call["result"]);
    }
    let src = include_str!("33/factory.rs");
    check_edit(
        src,
        h,
        16,
        1,
        "take",
        "let v = first;",
        &[("E0382", 17, 16)],
    );
    check_edit(src, h, 16, 2, "take", "let v = other;", &[]);
    check_edit(src, h, 17, 3, "take", "let v = third;", &[]);
}

#[test]
fn self_identifies_the_constructor_in_each_namespace() {
    let rows = example("33/spellings");
    for (i, at, fields, name) in [(0, 2, 1, "Label"), (1, 4, 2, "Ticket"), (2, 0, 0, "End")] {
        let events = &rows[i]["values"]["Ok"]["events"];
        let item = &events[at];
        assert_eq!(item["op"], "Build");
        assert_eq!(item["result"]["Whole"]["name"], name);
        assert_eq!(item["fields"].as_array().unwrap().len(), fields);
        assert_eq!(events[at + 1]["input"], json!({"From":at}));
    }
    let h = &rows[3]["values"]["Ok"];
    assert_eq!(h["events"][1]["op"], "Enter");
    assert_eq!(h["events"][2]["mode"], "Move");
    assert_eq!(h["events"][11]["op"], "Drop");
    assert_eq!(h["events"][11]["value"], 8);
    let src = include_str!("33/spellings.rs");
    check_edit(
        src,
        h,
        20,
        0,
        "read",
        "let v = &text;",
        &[("E0382", 20, 19)],
    );
    check_edit(src, h, 21, 2, "read", "let v = &a;", &[("E0382", 21, 20)]);
}

#[test]
fn a_qualified_bound_still_keeps_both_inputs() {
    let rows = example("33/picker");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["shared"]["results"], json!({"5":[2,3]}));
    for end in h["shared"]["ends"].as_array().unwrap() {
        assert_eq!(end["after"], 10);
    }
    let app = &rows[1]["proof"]["Ok"]["loans"]["instances"][0];
    assert_eq!(app["outlives"], json!([app["early"]]));
    assert_eq!(app["result"], app["early"][1]);
    let variables = app["early"]
        .as_array()
        .unwrap()
        .iter()
        .chain(
            app["annotation"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p.as_array().unwrap()),
        )
        .map(|v| v.as_u64().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(variables.len(), 6);
    let src = include_str!("33/picker.rs");
    check_edit(src, h, 10, 0, "assign", "a=0;", &[("E0506", 10, 9)]);
    check_edit(src, h, 10, 1, "assign", "b=0;", &[("E0506", 10, 9)]);
    check_edit(src, h, 11, 1, "assign", "b=0;", &[]);
    check_edit(src, h, 12, 3, "read", "q;", &[("E0506", 11, 9)]);
}

#[test]
fn the_local_and_standard_box_constructors_have_distinct_results() {
    let rows = example("33/own_box");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(h["events"][2]["result"]["Whole"]["name"], "crate::Box");
    assert_eq!(h["events"][5]["result"]["Whole"]["name"], "Box<u8>");
    assert_ne!(h["events"][2]["definition"], h["events"][5]["definition"]);
    assert_eq!(h["events"][9]["value"], 6);
}

#[test]
fn closed_shared_receivers_leave_the_other_impl_requirements_intact() {
    let rows = membership(
        "impl_conditions",
        r#"
struct Guard;
impl Guard where u8:Clone { fn make(n:u8)->u8{n} }
fn guarded(n:u8)->u8{Guard::make(n)}

trait Make { fn make()->u8; }
struct Other;
impl Make for Other { fn make()->u8{0} }
fn through_trait()->u8{Other::make()}

struct R;
impl R {
    fn value(self:&Self)->u8{0}
    fn count(& /* self */ self)->u8{0}
}
fn use_it(x:&R)->u8{R::value(x)}

struct Generic<T>(T);
impl<T> Generic<T>{fn n()->u8{1}}
fn type_argument()->u8{Generic::<u8>::n()}
"#,
    );
    assert_eq!(rows.len(), 9);
    let mut admitted = vec![];
    for row in rows {
        let f = row["name"].as_str().unwrap();
        if matches!(f, "R::value" | "R::count" | "use_it") {
            admitted.push(f.to_owned());
            assert_eq!(row["decision"], "Inside", "{row}");
            continue;
        }
        assert_eq!(row["decision"], "Outside", "{row}");
        assert!(
            row["written"].get("Err").is_some() && row["lowered"].get("Err").is_some(),
            "{row}"
        );
    }
    assert_eq!(admitted, ["R::value", "R::count", "use_it"]);
}

#[test]
fn qualified_placeholders_carry_transitive_static_and_vacuous_bounds() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("bounds.rs");
    std::fs::write(
        &src,
        r#"#![allow(unused)]
struct C;
impl C {
    fn k<'a:'b,'b>(x:&'a u8,y:&'b u8)->&'b u8{x}
    fn used<'a:'static>(x:&'a u8)->&'a u8{x}
    fn chain<'a:'b,'b:'c,'c>(x:&'a u8,y:&'c u8)->&'c u8{x}
    fn early<'a:'a>(x:&'a u8)->&'a u8{x}
    fn first(x:&u8)->&u8{x}
    fn inside(x:u8,y:u8){let r=Self::k(&x,&y);}
}
fn outside(x:u8,y:u8) {
   let a=C::k(&x,&y);
   let b=C::chain(&x,&y);
   let c=C::early(&x);
   let d=C::first(&x);
}
fn static_input(p:&'static u8) { let a=C::used(p); }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "qualified", &src);
    for r in &rows {
        assert!(r["proof"].get("Ok").is_some(), "{r}")
    }
    let result = |i: usize| &rows[i]["values"]["Ok"]["shared"]["results"];
    assert_eq!(*result(5), json!({"5":[2,3]}));
    assert_eq!(
        *result(6),
        json!({"5":[2,3],"11":[8,9],"16":[14],"21":[19]})
    );
    assert_eq!(*result(7), json!({"3":[]}));
    let apps = &rows[6]["proof"]["Ok"]["loans"]["instances"];
    assert_eq!(apps[1]["annotation"].as_array().unwrap().len(), 3);
    assert_eq!(apps[2]["annotation"].as_array().unwrap().len(), 1);
    assert_eq!(apps[2]["outlives"], json!([]));
    assert!(apps[3].get("annotation").is_none());
}

#[test]
fn materialized_zero_field_values_have_a_single_construction() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("unit.rs");
    std::fs::write(
        &src,
        r#"#![allow(unused)]
struct End;
fn read(_: End) {}
impl End {
    fn finish() -> Self { Self }
    fn keep() { let end = Self; read(end); }
    fn send() { read(Self); }
    fn pair() -> (Self, Self) { (Self, Self) }
    fn change(mut s: Self) { s = Self; }
    fn unused() { Self; }
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "unit", &src);
    for (i, consumer) in [(1, "Return"), (2, "Write"), (5, "Write"), (6, "Unused")] {
        let r = &rows[i];
        assert!(r["proof"].get("Ok").is_some(), "{r}");
        let h = &r["values"]["Ok"];
        let j = usize::from(i == 5);
        assert_eq!(h["events"][j]["op"], "Build");
        assert_eq!(h["events"][j + 1]["op"], consumer);
    }
    for i in [3, 4] {
        assert_eq!(rows[i]["decision"], "Outside");
    }
}
