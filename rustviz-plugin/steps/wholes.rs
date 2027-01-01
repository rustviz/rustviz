//! Whole values, read back through both independent checks.
use super::*;

fn inside(example: &str) -> Vec<Value> {
    let records = checked(example);
    for r in &records {
        assert_eq!(r["decision"], "Inside", "{example}: {r}");
    }
    records
}

#[test]
fn losing_a_ticket_and_copying_a_pair_need_no_triangle() {
    let rows = inside("13/tickets");
    let tickets = &rows[1]["values"]["Ok"];
    assert_eq!(
        rows[1]["written"]["Ok"]["bindings"][0]["ty"]["Whole"]["transfer"],
        "Move"
    );
    assert_eq!(gap(tickets, 11)[0]["exclusive"], false);
    assert_eq!(gap(tickets, 12)[0]["exclusive"], true);
    assert_eq!(gap(tickets, 12)[0]["take"], false);
    assert_eq!(gap(tickets, 13)[0]["read"], false);
    assert_eq!(gap(tickets, 13)[1]["take"], false);
    assert_eq!(gap(tickets, 14)[0]["read"], true);
    assert_eq!(gap(tickets, 14)[2]["read"], false);
    assert_eq!(gap(tickets, 14)[3]["read"], false);
    assert_eq!(gap(tickets, 14)[4]["take"], false);
    assert_eq!(
        ops(tickets)
            .iter()
            .filter(|(op, _)| *op == "Unused")
            .count(),
        2
    );
    let pair = &rows[2]["values"]["Ok"];
    assert_eq!(pair["events"][1]["mode"], "Copy");
    assert_eq!(gap(pair, 21)[0]["take"], Value::Null);
    assert_eq!(gap(pair, 21)[1]["read"], true);
    assert!(rows.iter().all(|r| r["proof"]["Ok"]["drops"] == json!([])));
}

#[test]
fn a_whole_drop_names_the_right_receipt() {
    let rows = inside("13/parcels");
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(gap(h, 19)[0]["exclusive"], false);
    assert_eq!(gap(h, 19)[0]["demands"][0]["by"]["Argument"]["operand"], 2);
    let events = h["events"].as_array().unwrap();
    let drops = events
        .iter()
        .filter(|e| e["op"] == "Drop")
        .collect::<Vec<_>>();
    assert_eq!(drops.len(), 2);
    assert_eq!(drops[0]["cause"], json!({"Exit":2}));
    assert_eq!(drops[1]["cause"], json!({"Replace":0}));
    assert_eq!(drops[1]["value"], 0);
    assert_eq!(rows[2]["proof"]["Ok"]["drops"], json!([]));
    assert_eq!(rows[3]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 4);
    assert_eq!(rows[4]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 2);
}

#[test]
fn every_reachable_type_must_belong_even_behind_an_empty_variant() {
    let rows = checked("13/whole_limits");
    for r in rows {
        let expected = if matches!(
            r["name"].as_str(),
            Some("valid" | "nested" | "after" | "without_names")
        ) {
            "Inside"
        } else {
            "Outside"
        };
        assert_eq!(r["decision"], expected, "{r}");
    }
}

#[test]
fn copy_is_a_compiler_property_not_a_guess_from_the_fields() {
    let rows = membership(
        "copy",
        r#"
#[derive(Copy, Clone)]
struct C(u32);
struct N(u32);
#[derive(Clone)]
struct M(u32);
impl Copy for M {}
struct Z;
fn traits(c:C, n:N, m:Option<M>, z:Z) { c; n; m; z; }
"#,
    );
    let traits = rows.iter().find(|r| r["name"] == "traits").unwrap();
    assert_eq!(traits["decision"], "Inside", "{traits}");
    for (b, mode) in traits["written"]["Ok"]["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["Copy", "Move", "Copy", "Move"])
    {
        assert_eq!(b["ty"]["Whole"]["transfer"], mode);
    }
}

#[test]
fn a_large_type_stops_at_a_measured_bound() {
    let mut code = String::from("type T0 = u8;\n");
    for i in 1..=9 {
        code.push_str(&format!("type T{i} = (T{0}, T{0});\n", i - 1));
    }
    code.push_str("fn wide(t:T9) {} fn neighbor(x: u8) {}");
    let rows = membership("wide", &code);
    assert_eq!(
        ledger(&rows),
        [("wide", "TooLarge"), ("neighbor", "Inside")]
    );
    assert_eq!(rows[0]["dimension"], "type");
    assert!(rows[0]["measured"].as_u64() > rows[0]["limit"].as_u64());
}

#[test]
fn overwriting_an_option_and_consuming_a_copy_preserve_the_right_duties() {
    let rows = inside("13/shelves");
    let reserve = &rows[1]["values"]["Ok"];
    assert_eq!(gap(reserve, 14)[0]["exclusive"], false);
    assert_eq!(gap(reserve, 15)[0]["exclusive"], true);
    assert_eq!(gap(reserve, 16)[0]["take"], Value::Null);
    assert_eq!(rows[1]["proof"]["Ok"]["drops"], json!([]));
    let spare = &rows[4]["values"]["Ok"];
    assert_eq!(gap(spare, 32)[0]["take"], false);
    assert_eq!(gap(spare, 32)[1]["read"], false);
    assert_eq!(gap(spare, 33)[0]["read"], false);
    let refill = &rows[5]["values"]["Ok"];
    let conflict = gap(refill, 39)[1]["invalid"]["Replace"].as_u64().unwrap() as usize;
    let events = &refill["events"];
    assert_eq!(events[conflict]["op"], "Drop");
    assert_eq!(events[conflict]["cause"], json!({"Replace":0}));
    assert_eq!(events[conflict]["value"], 0);
    assert_eq!(events[conflict + 1]["op"], "Write");
    assert_eq!(rows.len(), 6);
    for (record, count) in rows.iter().zip([0, 0, 1, 0, 1, 2]) {
        assert_eq!(
            record["proof"]["Ok"]["drops"].as_array().unwrap().len(),
            count
        );
    }
}

#[test]
fn rustc_checks_each_take_and_refill_with_the_rest_unchanged() {
    let rows = inside("13/tickets");
    let h = &rows[1]["values"]["Ok"];
    // Two independent reasons to reject this one edit. The borrow
    // is still live and the later read also needs the value.
    check_edit(
        include_str!("13/tickets.rs"),
        h,
        11,
        0,
        "take",
        "a;",
        &[("E0505", 11, 10), ("E0382", 13, 11)],
    );
    for (line, edit, denial) in [
        (11, "a = Ticket(3);", Some(("E0506", 11, 10))),
        (12, "a;", Some(("E0382", 13, 12))),
        (12, "a = Ticket(3);", None),
        (13, "a;", Some(("E0382", 13, 12))),
        (13, "a = Ticket(3);", None),
        (16, "a = Ticket(3);", None),
    ] {
        let key = if edit == "a;" { "take" } else { "assign" };
        check_edit(
            include_str!("13/tickets.rs"),
            h,
            line,
            0,
            key,
            edit,
            denial.as_slice(),
        );
    }
    let rows = inside("13/parcels");
    for (body, line, slot, key, edit, denial) in [
        (1, 19, 0, "take", "x;", Some(("E0505", 19, 18))),
        (
            1,
            19,
            0,
            "assign",
            "x = Parcel { address:String::new(), paid:true };",
            Some(("E0506", 19, 18)),
        ),
        (1, 22, 0, "take", "x;", Some(("E0382", 23, 22))),
        (3, 33, 2, "take", "bag;", None),
        (4, 39, 0, "take", "p;", None),
        (4, 40, 0, "take", "p;", Some(("E0382", 41, 40))),
    ] {
        check_edit(
            include_str!("13/parcels.rs"),
            &rows[body]["values"]["Ok"],
            line,
            slot,
            key,
            edit,
            denial.as_slice(),
        );
    }
}

#[test]
fn local_names_and_aliases_do_not_decide_which_contract_an_item_has() {
    let rows = membership(
        "names",
        r#"
struct String(u8);
struct Vec;
struct Option;
struct Box;
impl Box { fn new(n:u8) -> Self { Self } }
type Storage<T> = std::boxed::Box<T>;
fn good(n:String, v:Vec, o:Option) -> Storage<String> { Storage::new(n) }
fn fake() -> Box { Box::new(0) }
mod left { pub struct Item; }
mod right { pub struct Item; }
fn different(l: left::Item, r: right::Item) { l; r; }
"#,
    );
    let good = rows.iter().find(|r| r["name"] == "good").unwrap();
    assert_eq!(good["decision"], "Inside", "{good}");
    assert_eq!(
        good["written"]["Ok"]["result"]["Whole"]["name"],
        "Box<crate::String>"
    );
    let fake = rows.iter().find(|r| r["name"] == "fake").unwrap();
    assert_eq!(fake["decision"], "Inside", "{fake}");
    // A local inherent function returning the unit struct Box.
    // The library operation above returns Box<crate::String>.
    let local = &fake["written"]["Ok"]["result"]["Whole"];
    assert_eq!(local["name"], "crate::Box");
    assert_eq!(local["transfer"], "Move");
    let vars = &rows.last().unwrap()["written"]["Ok"]["bindings"];
    assert_eq!(vars[0]["ty"]["Whole"]["name"], "left::Item");
    assert_eq!(vars[1]["ty"]["Whole"]["name"], "right::Item");
    assert_ne!(
        vars[0]["ty"]["Whole"]["definitions"],
        vars[1]["ty"]["Whole"]["definitions"]
    );
}

#[test]
fn a_shared_formatting_address_can_refer_to_a_whole() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("show.rs");
    std::fs::write(
        &path,
        r#"
#![allow(unused)]
#[derive(Debug)]
struct Label;
impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("label")
    }
}
fn custom(x:Label) { println!("{x:?} {x}"); }
fn computed(x:Label) { println!("{:?}", Some(x)); }
fn via_ref(x:&Label) { println!("{x:?}"); }
fn nested(x:Vec<Option<String>>) { println!("{x:?}"); }
fn tuple(x:(i32,bool)) { println!("{x:?}"); }
fn box_text(x:String) -> Box<String> { Box::new(format!("{x}")) }
fn unit(n:i32) -> Box<()> { Box::new(println!("{n}")) }
fn see(r:&Vec<String>, text:String) {}
fn mix(p:Vec<String>, text:String) { see(&p, format!("{text}")); }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "show", &path);
    let mut count = 0;
    for r in &rows {
        match r["name"].as_str().unwrap() {
            "computed" => {
                assert_eq!(r["decision"], "Inside", "{r}");
                assert!(r["proof"]["Ok"].is_object(), "{r}");
                let events = &r["values"]["Ok"]["events"];
                assert_eq!(events[3]["op"], "Lend");
                assert_eq!(events[5]["op"], "EndTemporary");
                assert_eq!(events[5]["dropped"], false);
            }
            "custom" | "via_ref" | "nested" | "tuple" | "box_text" | "unit" | "mix" | "see" => {
                assert_eq!(r["decision"], "Inside", "{r}");
                assert!(r["proof"]["Ok"].is_object(), "{r}");
            }
            _ => continue,
        }
        count += 1;
    }
    assert_eq!(count, 9);
    let custom = rows.iter().find(|r| r["name"] == "custom").unwrap();
    let h = &custom["values"]["Ok"];
    assert_eq!(h["shared"]["loans"].as_object().unwrap().len(), 1);
    let args = &h["events"][3]["format"]["records"];
    assert_eq!(args[0]["constructor"], "new_debug");
    assert_eq!(args[1]["constructor"], "new_display");
    assert_eq!(
        (args[0]["argument"].as_u64(), args[1]["argument"].as_u64()),
        (Some(0), Some(0))
    );
    let page = output("page", "show", &path);
    assert!(
        page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["drawn"] == true)
            .count()
            == 9
    );
}

#[test]
fn the_formatter_holds_the_address_only_through_its_call() {
    let rows = inside("15/print_whole");
    assert_eq!(rows.len(), 5);
    for (r, count) in rows.iter().zip([1, 1, 1, 2, 1]) {
        let formats = &r["proof"]["Ok"]["loans"]["formatting"];
        assert_eq!(formats.as_array().unwrap().len(), count);
    }
    let tuple = &rows[0]["values"]["Ok"];
    assert_eq!(
        ops(tuple)[1..4],
        [("Borrow", 4), ("Complete", 4), ("Call", 4)]
    );
    assert!(rows[0]["proof"]["Ok"]["drops"]
        .as_array()
        .unwrap()
        .is_empty());
    let queue = &rows[1]["values"]["Ok"];
    let src = include_str!("15/print_whole.rs");
    check_edit(
        src,
        queue,
        9,
        0,
        "exclusive",
        "&mut bag;",
        &[("E0502", 9, 8)],
    );
    check_edit(src, queue, 10, 0, "exclusive", "&mut bag;", &[]);
    let reuse = &rows[3]["values"]["Ok"];
    check_edit(src, reuse, 21, 0, "exclusive", "&mut bag;", &[]);
    assert_eq!(
        ops(reuse)
            .into_iter()
            .filter(|&(op, _)| op == "Drop")
            .collect::<Vec<_>>(),
        [("Drop", 21), ("Drop", 24)]
    );
}

#[test]
fn a_separate_terminator_is_inside_the_statement() {
    let rows = inside("15/boundaries");
    assert_eq!(rows.len(), 5);
    let src = include_str!("15/boundaries.rs");
    let a = &rows[0]["values"]["Ok"];
    for n in [6, 7] {
        check_edit(src, a, n, 0, "read", "&v;", &[]);
    }
    for (row, inside) in [(0, vec![5]), (1, vec![12, 13, 14, 16]), (4, vec![29, 30])] {
        let gaps = rows[row]["values"]["Ok"]["gaps"].as_array().unwrap();
        for n in inside {
            assert!(gaps
                .iter()
                .all(|g| n < g["first"].as_u64().unwrap() || n > g["last"].as_u64().unwrap()));
        }
    }
}
