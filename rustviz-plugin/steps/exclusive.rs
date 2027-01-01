//! Ask separately about the caller's slot and the pointee. A function
//! call does not install a new value in a slot it borrowed.
use super::*;

fn all(file: &str) -> Vec<Value> {
    let rows = checked(file);
    for row in &rows {
        assert_eq!(row["decision"], "Inside", "{row}");
    }
    rows
}

#[test]
fn explicit_and_implicit_borrows_have_different_starts() {
    let rows = all("16/change");
    let fresh = &rows[6]["values"]["Ok"]["events"][0];
    assert_eq!(fresh["op"], "Call");
    assert!(fresh["definition"]
        .as_str()
        .unwrap()
        .ends_with("String::new"));
    assert_eq!(fresh["args"], json!([]));
    assert_eq!(fresh["result"], "String");
    let h = &rows[1]["values"]["Ok"];
    let p = &rows[1]["proof"]["Ok"]["loans"];
    let e = &h["events"];
    assert_eq!(e[2]["access"], json!({"kind":"Mutable","through":false}));
    assert_eq!(e[5]["access"], json!({"kind":"Reserved","through":false}));
    let links = &h["shared"]["forwarded"];
    assert_eq!(links.as_object().unwrap().len(), 1);
    assert_eq!(links["2"][0]["kind"], "Reserved");
    assert_eq!(p["issues"]["2"]["index"], 0);
    assert_eq!(p["forwarded"]["2"][0]["index"], 1);
    assert_eq!(p["issues"]["5"]["index"], 2);
    assert_eq!(p["activations"].as_object().unwrap().len(), 2);
    assert_eq!(p["activations"]["1"], p["ends"][0]["after"]);
    assert_eq!(p["activations"]["2"], p["ends"][1]["after"]);
    for row in 9..=11 {
        assert_eq!(gap(h, row)[0]["state"], json!({"Full":1}));
        assert_eq!(gap(h, row)[0]["exclusive"], true);
    }
    assert_eq!(e[8]["mode"], "Move");
    assert!(rows[1]["proof"]["Ok"]["drops"]
        .as_array()
        .unwrap()
        .is_empty());
    let p = &rows[4]["proof"]["Ok"]["loans"];
    assert_eq!(p["activations"].as_object().unwrap().len(), 2);
    assert_eq!(p["activations"]["0"], p["activations"]["1"]);
    assert_ne!(p["issues"]["2"]["reserve"], p["issues"]["3"]["reserve"]);
    let p = &rows[5]["proof"]["Ok"]["loans"];
    assert_eq!(p["forwarded"].as_object().unwrap().len(), 2);
    assert_eq!(p["activations"]["1"], p["activations"]["3"]);
}

#[test]
fn a_reservation_coexists_with_a_shared_read_until_the_call() {
    let rows = all("16/reservations");
    let count = &rows[0]["values"]["Ok"];
    let e = &count["events"];
    assert_eq!(e[1]["access"]["kind"], "Reserved");
    assert_eq!(e[2]["op"], "Borrow");
    assert!(e[2].get("access").is_none());
    let ends = &count["shared"]["ends"];
    assert_eq!(ends[0]["issue"], 2);
    assert_eq!(ends[1]["issue"], 1);
    let prepare = &rows[2]["values"]["Ok"];
    assert_eq!(gap(prepare, 19)[0]["demands"].as_array().unwrap().len(), 2);
    assert_eq!(gap(prepare, 20)[0]["demands"].as_array().unwrap().len(), 1);
    assert_eq!(gap(prepare, 22)[1]["invalid"], json!({"Activation":9}));
    let src = include_str!("16/reservations.rs");
    check_edit(src, prepare, 20, 1, "read", "old;", &[]);
    check_edit(src, prepare, 22, 1, "read", "old;", &[("E0502", 18, 17)]);
    check_edit(
        src,
        prepare,
        20,
        0,
        "take",
        "s;",
        &[("E0505", 20, 18), ("E0382", 23, 20)],
    );
    let immediate = &rows[4]["values"]["Ok"];
    check_edit(src, immediate, 31, 0, "read", "&s;", &[("E0502", 31, 30)]);
    check_edit(
        src,
        immediate,
        31,
        0,
        "exclusive",
        "&mut s;",
        &[("E0499", 31, 30)],
    );
    check_edit(src, immediate, 34, 0, "take", "s;", &[]);
}

#[test]
fn a_fixed_pointer_allows_mutation_and_a_reserved_one_allows_replacement() {
    let rows = all("16/reservations");
    let suffix = &rows[3]["values"]["Ok"];
    let s = &gap(suffix, 26)[0];
    assert_eq!(s["exclusive"], false);
    assert_eq!(s["through"], json!({"read":true,"write":true}));
    assert_eq!(s["assign"], false);
    let src = include_str!("16/reservations.rs");
    check_edit(src, suffix, 26, 0, "take", "s;", &[("E0382", 27, 26)]);
    check_edit(src, suffix, 27, 0, "take", "s;", &[]);
    let through = &rows[5]["values"]["Ok"];
    assert_eq!(
        gap(through, 38)[0]["through"],
        json!({"read":true,"write":false})
    );
    assert_eq!(gap(through, 41)[0]["through"]["write"], true);
    for row in [38, 39] {
        check_edit(src, through, row, 0, "read", "let _ = &r;", &[]);
        check_edit(src, through, row, 0, "through.read", "let _ = &*r;", &[]);
    }
    check_edit(
        src,
        through,
        38,
        0,
        "assign",
        "r = Box::leak(Box::new(String::new())); r.push('!');",
        &[],
    );
    check_edit(
        src,
        through,
        38,
        0,
        "exclusive",
        "&mut r;",
        &[("E0499", 38, 37)],
    );
    check_edit(src, through, 42, 0, "take", "r;", &[]);
}

#[test]
fn an_exclusive_borrow_expires_old_references_without_an_assignment() {
    let rows = all("16/permissions");
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(gap(h, 13)[1]["invalid"], json!({"Borrow":7}));
    assert_eq!(gap(h, 14)[2]["read"], true);
    assert_eq!(gap(h, 14)[1]["read"], false);
    let src = include_str!("16/permissions.rs");
    check_edit(src, h, 12, 1, "read", "old;", &[]);
    check_edit(src, h, 13, 1, "read", "old;", &[("E0502", 12, 10)]);
    let softened = &rows[3]["values"]["Ok"];
    assert_eq!(
        softened["events"][1]["access"],
        json!({"kind":"Shared","through":true})
    );
    assert_eq!(
        softened["events"][4]["access"],
        json!({"kind":"Reserved","through":true})
    );
    let h = &rows[5]["values"]["Ok"];
    assert_eq!(gap(h, 27)[0]["hidden_by"], 2);
    assert_eq!(gap(h, 27)[0]["demands"][0]["issue"], 2);
    assert_eq!(gap(h, 27)[2]["read"], true);
}

#[test]
fn silent_inputs_cannot_cross_a_possible_mutation() {
    let rows = checked("16/contents");
    assert_eq!(
        ledger(&rows),
        [
            ("bump", "Inside"),
            ("before", "Outside"),
            ("after", "Inside"),
            ("independent", "Inside"),
            ("inspect", "Inside"),
            ("shared", "Inside"),
            ("append", "Inside"),
        ]
    );
    assert_eq!(rows[1]["written"]["Err"]["reason"], "ChangedOperand");
    let append = &rows[6]["proof"]["Ok"]["loans"];
    assert_eq!(append["temporaries"].as_object().unwrap().len(), 1);
    assert_eq!(append["activations"].as_object().unwrap().len(), 1);
    let h = &rows[5]["values"]["Ok"];
    assert_eq!(gap(h, 23)[0]["through"], json!({"read":true,"write":false}));
    assert_eq!(gap(h, 26)[0]["through"]["write"], true);
    let events = rows[6]["values"]["Ok"]["events"].as_array().unwrap();
    assert_eq!(events[7]["args"][1], json!({"From":5}));
    assert_eq!(rows[6]["values"]["Ok"]["shared"]["slices"], json!([5]));
    assert_eq!(append["slices"]["5"]["at"], json!([1, 3]));
}

#[test]
fn the_shared_address_ends_before_the_push_activates() {
    let rows = all("16/reservations");
    let row = rows.iter().find(|r| r["name"] == "snapshot").unwrap();
    let proof = &row["proof"]["Ok"]["loans"];
    assert_eq!(proof["formatting"].as_array().unwrap().len(), 2);
    assert_eq!(proof["activations"].as_object().unwrap().len(), 2);
    let h = &row["values"]["Ok"];
    assert_eq!(gap(h, 47)[0]["demands"].as_array().unwrap().len(), 2);
    assert_eq!(gap(h, 48)[0]["demands"].as_array().unwrap().len(), 1);
    let src = include_str!("16/reservations.rs");
    check_edit(src, h, 48, 1, "read", "view;", &[]);
    check_edit(src, h, 50, 1, "read", "view;", &[("E0502", 46, 45)]);
    check_edit(src, h, 51, 0, "exclusive", "&mut words;", &[]);
}

#[test]
fn an_impl_item_is_neither_its_caller_nor_a_trait_declaration() {
    let cases = membership(
        "impl_or_trait",
        r#"
struct P(u8);
trait Score {
    fn default_score() -> u8 { 0 }
    fn score() -> u8;
}
impl Score for P {
    fn score() -> u8 { 1 }
}
impl P {
    fn new(n: u8) -> P { P(n) }
}
fn use_it() -> P { P::new(2) }
fn free(n: u8) -> P { P(n) }
"#,
    );
    let reasons: Vec<_> = cases
        .iter()
        .map(|v| v["written"]["Err"]["reason"].clone())
        .collect();
    assert_eq!(
        json!(reasons),
        json!(["FunctionItem", "ImplItem", null, null, null])
    );
    for row in &cases[2..] {
        assert_eq!(row["decision"], "Inside");
    }
}

#[test]
fn a_unit_block_delivers_at_its_brace_after_the_call_releases_the_receiver() {
    let rows = all("16/unit_tails");
    assert_eq!(rows.len(), 5);
    for (row, line) in rows[1..].iter().zip([7, 13, 20, 26]) {
        let h = &row["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        let issue = events.iter().position(|e| e["op"] == "Borrow").unwrap();
        let ends = h["shared"]["ends"].as_array().unwrap();
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["issue"], issue);
        let after = ends[0]["after"].as_u64().unwrap() as usize;
        assert_eq!(events[after]["op"], "Complete");
        assert_eq!(events[after]["row"], line);
        if row["name"] == "argument" || row["name"] == "result" {
            assert!(events[after + 1..]
                .iter()
                .any(|e| e["op"] == "Call" && e["row"] == line + 1));
        }
    }
}
