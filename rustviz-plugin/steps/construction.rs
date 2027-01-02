//! One input per field in source order, independent of the order of
//! the actual MIR positions. Check prefixes, not just final counts.
use super::*;

fn read(file: &str) -> Vec<Value> {
    let rows = checked(file);
    for r in &rows {
        let outside = matches!(r["name"].as_str(), Some("patch" | "changed"));
        assert_eq!(
            r["decision"],
            if outside { "Outside" } else { "Inside" },
            "{r}"
        );
    }
    rows
}

fn event<'a>(history: &'a Value, action: &str) -> &'a Value {
    history["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["op"] == action)
        .unwrap()
}

#[test]
fn staged_fields_keep_their_own_receipts() {
    let rows = read("14/fields");
    let h = &rows[2]["values"]["Ok"];
    let pack = event(h, "Build");
    let parts = &pack["fields"];
    assert_eq!(parts[0]["field"]["index"], 1);
    assert_eq!(parts[1]["field"]["index"], 0);
    let received = |n: usize| {
        let k = parts[n]["element"]["Produced"].as_u64().unwrap() as usize;
        let read = &h["events"][k];
        assert_eq!(read["mode"], "Move");
        assert_eq!(read["source"]["slot"], 0);
        read["receipt"].as_u64().unwrap() as usize
    };
    assert_eq!(received(0), 0);
    assert_eq!(h["events"][received(1)]["op"], "Write");
    assert_eq!(gap(h, 23)[0]["read"], false);
    assert_eq!(gap(h, 24)[0]["read"], true);
    assert_eq!(gap(h, 24)[0]["take"], false);
    assert_eq!(gap(h, 24)[0]["exclusive"], true);
    assert_eq!(rows[2]["proof"]["Ok"]["drops"], json!([]));
    let pair = &rows[3]["values"]["Ok"];
    assert_eq!(gap(pair, 32)[0]["exclusive"], true);
    let gets: Vec<_> = pair["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "Read" && e["source"]["slot"] == 0)
        .collect();
    assert_eq!(gets.len(), 2);
    assert!(gets.iter().all(|e| e["mode"] == "Copy"));
    assert_ne!(gets[0]["receipt"], gets[1]["receipt"]);
}

#[test]
fn the_two_orders_of_aggregate_replacement() {
    let rows = read("14/replace_whole");
    for (index, sequence) in [
        (0, ["Drop", "Build", "Write"]),
        (1, ["Build", "Drop", "Write"]),
    ] {
        let h = &rows[index]["values"]["Ok"];
        let e = h["events"].as_array().unwrap();
        let start = e
            .iter()
            .position(|v| v["op"] == "Build" || v["op"] == "Drop")
            .unwrap();
        for (action, want) in e[start..].iter().zip(sequence) {
            assert_eq!(action["op"], want);
        }
        let k = h["shared"]["references"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()["lost"]["Replace"]
            .as_u64()
            .unwrap() as usize;
        assert_eq!(e[k]["cause"], json!({"Replace":0}));
        assert_eq!(e[k]["value"], 0);
    }
    let last = &rows[2]["values"]["Ok"];
    assert!(last["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["cause"] != json!({"Replace":0})));
    let twice = rows[3]["values"]["Ok"]["events"].as_array().unwrap();
    let replaced: Vec<_> = twice
        .iter()
        .filter(|e| e["cause"] == json!({"Replace":0}))
        .collect();
    assert_eq!(replaced.len(), 2);
    assert_eq!(replaced[0]["value"], 0);
    let refill = replaced[1]["value"].as_u64().unwrap() as usize;
    assert_eq!(twice[refill]["op"], "Write");
    assert_eq!(twice[refill]["row"], 24);
}

#[test]
fn aliased_variants_and_zero_input_results_are_explicit() {
    let r = read("14/variants");
    let pack = event(&r[0]["values"]["Ok"], "Build");
    assert_eq!(pack["shape"]["constructor"]["Variant"]["name"], "Label");
    let none = &r[2]["values"]["Ok"];
    let clear = event(none, "Build");
    assert_eq!(clear["fields"], json!([]));
    assert_eq!(clear["shape"]["constructor"]["Variant"]["name"], "None");
    assert_eq!(r[2]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 2);
    let unused = &r[5]["values"]["Ok"];
    assert_eq!(
        ops(unused).iter().filter(|(a, _)| *a == "Unused").count(),
        2
    );
    assert_eq!(r[5]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 1);
}

#[test]
fn literals_have_a_position_before_the_next_field_starts() {
    let r = read("14/ingredients");
    let h = &r[0]["values"]["Ok"];
    let first = &event(h, "Build")["fields"][0]["element"]["Constant"];
    assert_eq!(first["cut"], 1);
    assert_eq!(first["row"], 4);
    assert_eq!(first["value"]["value"]["Scalar"]["bits"], "1");
    assert_eq!(event(h, "Build")["row"], 6);
    assert_eq!(r[3]["written"]["Err"]["reason"], "ChangedOperand");
    let units = &event(&r[4]["values"]["Ok"], "Build")["fields"];
    for (n, shape) in ["Unit", "ImplicitUnit", "ImplicitUnit"].iter().enumerate() {
        assert_eq!(units[n]["element"]["Constant"]["value"]["value"], *shape);
    }
}

#[test]
fn input_to_an_outer_call_can_still_be_holding_the_loan() {
    let r = read("14/waiting");
    let h = &r[1]["values"]["Ok"];
    let slot = &gap(h, 10)[0];
    assert_eq!(slot["exclusive"], false);
    assert_eq!(slot["take"], false);
    assert_eq!(slot["assign"], false);
    assert!(slot["demands"][0]["by"]["Argument"].is_object());
    assert_eq!(gap(h, 13)[0]["exclusive"], true);
    let ended = &gap(&r[3]["values"]["Ok"], 20)[0];
    assert_eq!(ended["exclusive"], true);
    assert_eq!(ended["take"], false);
    let still = &gap(&r[4]["values"]["Ok"], 27)[0];
    assert_eq!(still["exclusive"], false);
    assert!(still["demands"][0]["by"]["Named"].is_object());
}

#[test]
fn rustc_observes_the_prefix_in_the_middle_of_a_construction() {
    let rows = read("14/fields");
    let h = &rows[2]["values"]["Ok"];
    for (line, key, edit, reason) in [
        (23, "read", "let q = &a;", Some(("E0382", 23, 21))),
        (23, "assign", "a = String::new();", None),
        (24, "take", "a;", Some(("E0382", 25, 24))),
        (24, "exclusive", "let q = &mut a;", None),
    ] {
        check_edit(
            include_str!("14/fields.rs"),
            h,
            line,
            0,
            key,
            edit,
            reason.as_slice(),
        );
    }
    let rows = read("14/waiting");
    for (index, line, key, edit, reason) in [
        (
            1,
            10,
            "exclusive",
            "let q = &mut p;",
            Some(("E0502", 10, 8)),
        ),
        (1, 10, "assign", "p = Vec::new();", Some(("E0506", 10, 8))),
        (1, 13, "exclusive", "let q = &mut p;", None),
        (3, 20, "exclusive", "let q = &mut p;", None),
        (3, 20, "take", "p;", Some(("E0382", 21, 20))),
        (
            4,
            27,
            "exclusive",
            "let q = &mut p;",
            Some(("E0502", 27, 26)),
        ),
    ] {
        check_edit(
            include_str!("14/waiting.rs"),
            &rows[index]["values"]["Ok"],
            line,
            0,
            key,
            edit,
            reason.as_slice(),
        );
    }
}

#[test]
fn resolution_positions_and_grouping_survive_lowering() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("positions.rs");
    std::fs::write(
        &path,
        r#"
#![allow(unused)]
use std::option::Option::Some as None;
struct Pair(i32,bool);
type Maybe = Option<Pair>;
fn repack(s:String) -> Option<String> { None(s) }
fn reverse() -> Pair { Pair { 1:false, 0:42 } }
fn grouped() {
    let a = (((-128i8)), ((())), -0.0, ('é'), {42;});
    let b = Maybe::None;
    let c = Option::<i32>::Some(3);
    let d = Some::<Pair>(Pair(2,true));
}
fn more(mut pair:(bool,i32)) {
    pair = ((true), -1);
    let p = (pair, {pair=(false,3);pair});
}
fn split(mut x:i32) { let p = (x, {}, x = 9, {x}); }
fn first(a:String)->(String,) { ({a},) }
fn second()->Option<Pair> { ((Some))(Pair {1:true, 0:3}) }
fn many() {
    Pair(1,true); Pair(2,true); Pair(3,true);
    Pair(4,true); Pair(5,true); Pair(6,true);
    Pair(7,true); Pair(8,true); Pair(9,true);
    Pair(10,true);
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "positions", &path);
    assert_eq!(rows.len(), 8);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    let shape = &event(&rows[0]["values"]["Ok"], "Build")["shape"];
    assert_eq!(shape["constructor"]["Variant"]["name"], "Some");
    let fields = &event(&rows[1]["values"]["Ok"], "Build")["fields"];
    assert_eq!(fields[0]["field"]["index"], 1);
    assert_eq!(fields[1]["field"]["index"], 0);
    let page = output("page", "positions", &path);
    let panel = page["timeline_panel"].as_str().unwrap();
    assert!(panel.contains("◇10"));
    assert!(panel.contains("Option&lt;String&gt; (Some)"));
}

#[test]
fn the_tuple_of_formatting_addresses_is_not_a_public_field() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("format_fields.rs");
    std::fs::write(
        &path,
        r#"
#![allow(unused)]
struct Tag { label: String, printed: () }
fn show(x:String) -> Tag { Tag { printed: println!("{x}"), label: format!("{x}") } }
fn pair(x:String) -> ((),String) { (println!("{x}"), x) }
fn block(x:String) -> Option<String> { Some({format!("{x}")}) }
fn take(p: &i32, q: Option<i32>) {}
fn calls(mut x:i32) { take(&x, Some(x)); }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "format_fields", &path);
    assert_eq!(rows.len(), 5);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    for row in &rows[..3] {
        let h = &row["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        assert_eq!(events.iter().filter(|e| e["op"] == "Build").count(), 1);
        let fields = event(h, "Build")["fields"].as_array().unwrap();
        for field in fields {
            let k = field["element"]["Produced"].as_u64().unwrap() as usize;
            assert!(events[k]["format"].is_object() || events[k]["op"] == "Read");
        }
    }
    let panel = output("page", "format_fields", &path);
    let text = panel["timeline_panel"].as_str().unwrap();
    assert!(text.contains("The result of println! goes into ◇1, a new Tag (field printed)."));
    assert!(text.contains("take has returned, so this immutable borrow of x ends here."));
}

#[test]
fn tuple_link_is_the_opening_that_contains_the_separator() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("tuple_links.rs");
    let text = r#"#![allow(unused)]
fn string(x:i32) -> (String,i32) { ((format!("{x}")), x) }
fn unit() -> ((),) { ((( /* head */ ( ( /* ( */ println!() ) ) /* ) */, ))) }
fn plain(x:i32) -> (i32,i32) { ((( /* first */ ((x)), x ))) }
fn nested(x:i32) -> ((String,),()) {
    (
        (
            ((format!("(, {} )", x))),
        ),
        ()
    )
}
"#;
    std::fs::write(&path, text).unwrap();
    let heads = [
        &["((format!"][..],
        &["( /* head */"],
        &["( /* first */"],
        &["(\n            ((format!", "(\n        (\n"],
    ];
    let rows = trace_path("checked", "tuple_links", &path);
    assert_eq!(rows.len(), heads.len());
    for (r, markers) in rows.iter().zip(heads) {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
        let builds: Vec<_> = r["values"]["Ok"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["op"] == "Build")
            .collect();
        assert_eq!(builds.len(), markers.len());
        for (e, expected) in builds.iter().zip(markers) {
            let start = text.find(expected).unwrap();
            let head = &e["shape"]["head"];
            assert_eq!(head["start"], start);
            assert_eq!(head["end"], start + 1);
        }
    }
    let page = output("page", "tuple_links", &path);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["drawn"] == true));
}

#[test]
fn a_forwarded_first_element_is_an_outside_invocation() {
    let rows = membership(
        "forwarded_input",
        r#"
macro_rules! id { ($x:expr) => { $x }; }
fn before(x:i32) -> (i32,) { (x,) }
fn hidden(x:i32) -> (i32,) { (id!(x),) }
fn after(x:i32) -> (String,) { ((format!("{x}")),) }
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("before", "Inside"),
            ("hidden", "Outside"),
            ("after", "Inside")
        ]
    );
}
