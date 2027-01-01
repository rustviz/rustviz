//! Resolve the outer lifetimes at a shared receiver, including
//! constraints written on the enclosing impl.
use super::*;

fn verified(input: &str) -> Vec<Value> {
    let rows = checked(input);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
        assert_eq!(
            r["written"]["Ok"]["interfaces"],
            r["lowered"]["Ok"]["interfaces"]
        );
    }
    rows
}

fn own(row: &Value) -> &Value {
    &row["written"]["Ok"]["interfaces"][row["owner"].as_u64().unwrap().to_string()]
}

#[test]
fn a_fixed_reference_allows_writes_only_at_the_right_breaks() {
    let rows = verified("43/waiting_method");
    let h = &rows[1]["values"]["Ok"];
    let src = include_str!("43/waiting_method.rs");
    for (row, write) in [(10, true), (11, false), (12, false), (13, true)] {
        let reference = &gap(h, row)[1];
        assert_eq!(reference["assign"], false);
        assert_eq!(reference["through"], json!({"read":true,"write":write}));
        let denied = [("E0506", row, 10)];
        check_insertion(
            src,
            row,
            "*p = 1;",
            write,
            if write { &[] } else { &denied },
        );
    }
    let demands = &gap(h, 11)[1]["demands"];
    assert_eq!(
        *demands,
        json!([{"issue":3,"by":{"Argument":{"operand":3,"call":5}}}])
    );
}

#[test]
fn a_receiver_notice_belongs_only_to_the_method_it_describes() {
    let rows = checked("43/book_methods");
    let src = include_str!("43/book_methods.rs");
    assert_eq!(rows[0]["decision"], "Inside");
    for (r, reason, token) in [
        (1, "MutableReceiver", "&mut self"),
        (2, "Receiver", "self"),
        (3, "Call", "book.edit()"),
    ] {
        let error = &rows[r]["written"]["Err"];
        assert_eq!(error["reason"], reason);
        let site = &error["site"];
        assert_eq!(
            &src[site["start"].as_u64().unwrap() as usize..site["end"].as_u64().unwrap() as usize],
            token
        );
    }
    let typed = checked("43/typed_methods");
    assert_eq!(typed[0]["decision"], "Inside");
    for row in &typed[1..3] {
        assert_eq!(row["written"]["Err"]["reason"], "MutableReceiver");
    }
    assert_eq!(typed[3]["written"]["Err"]["reason"], "ImplItem");
}

#[test]
fn the_output_of_an_alias_receiver_can_name_a_different_argument() {
    let rows = verified("39/elided_receiver");
    assert_eq!(
        ledger(&rows),
        [
            ("S::ordinary", "Inside"),
            ("S::aliased", "Inside"),
            ("direct", "Inside"),
            ("alias", "Inside")
        ]
    );
    for (index, needed) in [(0usize, 2), (1, 3)] {
        let s = own(&rows[index]);
        assert_eq!(s["selected"], json!([index]));
        assert_eq!(s["output"], s["inputs"][index]);
        assert_ne!(s["inputs"][0], s["inputs"][1]);
        let caller = &rows[2 + index];
        let event = &caller["values"]["Ok"]["events"][5];
        assert_eq!(event["args"], json!([{"From":2},{"From":3}]));
        assert_eq!(event["requires"][0]["position"], index);
        assert_eq!(
            caller["values"]["Ok"]["shared"]["results"],
            json!({"5":[needed]})
        );
        let proof = &caller["proof"]["Ok"]["loans"];
        let formal = &proof["formals"][index];
        assert_eq!(formal["argument"], index);
        assert_eq!(proof["instances"][0]["result"], formal["region"]);
    }
    let src = include_str!("39/elided_receiver.rs");
    let direct = &rows[2]["values"]["Ok"];
    check_edit(src, direct, 13, 0, "assign", "s=S;", &[("E0506", 13, 12)]);
    check_edit(src, direct, 13, 1, "assign", "y=2;", &[]);
    check_edit(src, direct, 15, 0, "assign", "s=S;", &[]);
    check_edit(src, direct, 16, 3, "read", "q;", &[("E0506", 15, 12)]);

    let alias = &rows[3]["values"]["Ok"];
    check_edit(src, alias, 20, 0, "assign", "s=S;", &[]);
    check_edit(src, alias, 20, 1, "assign", "y=2;", &[("E0506", 20, 19)]);
    check_edit(src, alias, 22, 1, "assign", "y=2;", &[]);
    check_edit(src, alias, 23, 3, "read", "q;", &[("E0506", 22, 19)]);
}

#[test]
fn the_parent_bound_is_required_at_the_definition_and_both_calls() {
    let rows = verified("39/impl_lifetime");
    for (index, expected) in [(0usize, json!([0, 1])), (1, json!([1]))] {
        let s = own(&rows[index]);
        assert_eq!(s["selected"], expected);
        assert_eq!(s["output"], s["inputs"][1]);
        let ass = &rows[index]["proof"]["Ok"]["loans"]["assumptions"];
        let app = &rows[2 + index]["proof"]["Ok"]["loans"]["instances"][0];
        assert_eq!(app["result"], app["early"][1]);
        if index == 0 {
            assert_eq!(s["bounds"], json!([s["inputs"]]));
            assert_eq!(ass, &json!([[1, 2]]));
            assert_eq!(app["outlives"], json!([app["early"]]));
        } else {
            assert_eq!(s["bounds"], json!([]));
            assert!(ass.is_null());
            assert_eq!(app["outlives"], json!([]));
        }
    }
    let src = include_str!("39/impl_lifetime.rs");
    let both = &rows[2]["values"]["Ok"];
    assert_eq!(both["shared"]["results"], json!({"5":[2,3]}));
    check_edit(src, both, 16, 0, "assign", "s=Bound;", &[("E0506", 16, 15)]);
    check_edit(src, both, 16, 1, "assign", "y=1;", &[("E0506", 16, 15)]);
    check_edit(src, both, 17, 0, "assign", "s=Bound;", &[]);
    check_edit(src, both, 17, 1, "assign", "y=1;", &[]);
    let one = &rows[3]["values"]["Ok"];
    assert_eq!(one["shared"]["results"], json!({"5":[3]}));
    check_edit(src, one, 23, 0, "assign", "s=Free;", &[]);
    check_edit(src, one, 23, 1, "assign", "y=1;", &[("E0506", 23, 22)]);
    check_edit(src, one, 24, 2, "read", "r;", &[]);
}

#[test]
fn two_clauses_connect_the_receiver_to_the_result_in_both_spellings() {
    let rows = verified("39/receiver_bounds");
    let decl = own(&rows[0]);
    assert_eq!(decl["selected"], json!([0, 1]));
    assert_eq!(decl["parameters"].as_array().unwrap().len(), 3);
    assert_eq!(
        rows[0]["proof"]["Ok"]["loans"]["assumptions"],
        json!([[1, 2], [2, 3]])
    );
    let proof = &rows[1]["proof"]["Ok"]["loans"];
    for index in [0usize, 1] {
        let app = &proof["instances"][index];
        let a = &app["early"];
        assert_eq!(a.as_array().unwrap().len(), 3);
        assert_eq!(app["outlives"], json!([[a[0], a[1]], [a[1], a[2]]]));
        assert_eq!(app["result"], a[2]);
        assert_eq!(proof["formals"][2 * index]["region"], a[0]);
        assert_eq!(proof["formals"][2 * index + 1]["region"], a[2]);
    }
    let src = include_str!("39/receiver_bounds.rs");
    let h = &rows[1]["values"]["Ok"];
    check_edit(src, h, 14, 0, "assign", "b=Bridge;", &[("E0506", 14, 13)]);
    check_edit(
        src,
        h,
        14,
        1,
        "assign",
        "s=String::new();",
        &[("E0506", 14, 13)],
    );
    check_edit(src, h, 16, 0, "assign", "b=Bridge;", &[]);
    check_edit(src, h, 16, 1, "assign", "s=String::new();", &[]);
}

#[test]
fn the_saved_receiver_is_read_and_the_other_input_can_supply_the_result() {
    let rows = verified("39/receiver_paths");
    let h = &rows[3]["values"]["Ok"];
    let e = h["events"].as_array().unwrap();
    let via = e
        .iter()
        .find(|x| x["definition"] == "Data::select")
        .unwrap();
    let pos = via["args"][0]["From"].as_u64().unwrap() as usize;
    assert_eq!(e[pos]["op"], "Read");
    assert_eq!(e[pos]["mode"], "Copy");
    assert_eq!(via["requires"][0]["position"], 1);
    let other = e
        .iter()
        .find(|x| x["definition"] == "Data::as_str")
        .unwrap();
    assert!(other.get("slice_of").is_none());
    assert_eq!(other["requires"][0]["position"], 0);
    assert_eq!(
        e.iter().filter(|x| x["definition"] == "Data::view").count(),
        2
    );
    let src = include_str!("39/receiver_paths.rs");
    check_edit(src, h, 17, 0, "take", "let probe=d;", &[("E0382", 18, 17)]);
    check_edit(src, h, 18, 3, "read", "z;", &[]);
    check_edit(src, h, 18, 2, "read", "v;", &[("E0505", 17, 12)]);
    check_edit(src, h, 18, 4, "read", "first;", &[("E0505", 17, 14)]);
    check_edit(src, h, 18, 5, "read", "other;", &[("E0505", 17, 15)]);
}

#[test]
fn forwarding_in_the_same_impl_uses_fresh_arguments() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("forward.rs");
    std::fs::write(
        &path,
        r#"#![allow(unused)]
struct R;
type A = R;
impl<'a> R {
    fn echo(&'a self) -> &'a Self { self }
    fn twice(&'a self) -> &'a Self { Self::echo(self).echo() }
}
impl R {
    fn other(self: &A, s: &u8) -> &u8 { s }
    fn forward<'b>(&self, s: &'b u8) -> &'b u8 { self.other(s) }
    fn visit(&self) {}
}
fn tail(r: R) {
    {
        r.visit()
    }
}
fn named(r: R) {
    {
        R::visit(&r)
    }
}
fn next(r: R) {
    let saved = R::echo(&r).twice();
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "forward", &path);
    for row in &rows {
        assert_eq!(row["decision"], "Inside", "{row}");
        assert!(row["proof"]["Ok"].is_object(), "{row}");
    }
    let get = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    let twice = get("R::twice");
    let calls = &twice["proof"]["Ok"]["loans"]["instances"];
    assert_ne!(calls[0]["early"][0], calls[1]["early"][0]);
    for i in [0usize, 1] {
        assert_eq!(calls[i]["result"], calls[i]["early"][0]);
    }
    assert_eq!(
        twice["values"]["Ok"]["shared"]["results"],
        json!({"3":[],"5":[]})
    );
    assert_eq!(
        get("next")["values"]["Ok"]["shared"]["results"],
        json!({"3":[1],"5":[1]})
    );
    assert_eq!(
        get("R::forward")["values"]["Ok"]["events"][5]["requires"][0]["position"],
        1
    );

    // Complete the borrow at the call, then hand out the unit
    // result on leaving the inner block, in either spelling.
    for (name, line) in [("tail", 15), ("named", 20)] {
        let h = &get(name)["values"]["Ok"];
        let events = &h["events"];
        assert_eq!(events[2]["op"], "Complete");
        assert_eq!(events[2]["row"], line);
        assert_eq!(h["shared"]["ends"][0]["after"], 2);
        assert_eq!(events[3]["op"], "Call");
        assert_eq!(events[3]["row"], line + 1);
        assert_eq!(events[4]["op"], "Return");
        assert_eq!(events[4]["row"], line + 1);
    }
}

#[test]
fn the_receiver_is_shared_and_on_a_closed_concrete_type() {
    let rows = membership(
        "shapes",
        r#"
struct Member;
impl Member {
    fn take(self) {}
    fn update(&mut self) {}
    fn boxed(self: Box<Self>) {}
    fn read(&self)->u8 {1}
}
fn temporary() { Member.read(); }
fn call(x:Member){x.take();}
fn mutable(mut x:Member){x.update();}
fn boxed_call(x: Box<Member>){x.boxed();}

struct Another;
impl Another where u8:Copy {fn condition(&self)->&Self{self}}
fn direct(x:&Another){x.condition();}
fn qualified(x:&Another){Another::condition(x);}

trait Named{fn name(&self)->&str;}
impl Named for Member{fn name(&self)->&str{"tag"}}
fn via_trait(x:&Member){x.name();}
"#,
    );
    let mut allowed = vec![];
    for r in &rows {
        let name = r["name"].as_str().unwrap();
        if r["decision"] == "Inside" {
            allowed.push(name);
        } else {
            assert_eq!(r["decision"], "Outside", "{r}");
        }
        if matches!(
            name,
            "Another::condition" | "direct" | "qualified" | "via_trait"
        ) {
            assert!(
                r["lowered"].get("Err").is_some() && r["written"].get("Err").is_some(),
                "{r}"
            );
        }
    }
    assert_eq!(allowed, ["Member::read", "call", "mutable"]);
    for row in rows.iter().filter(|r| r["decision"] == "Inside") {
        assert!(
            row["written"]["Ok"].is_object() && row["lowered"]["Ok"].is_object(),
            "{row}"
        );
    }
}
