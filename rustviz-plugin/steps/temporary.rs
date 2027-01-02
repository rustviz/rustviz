//! A clone supplied by address stays owned by the caller until
//! the statement ends. The call needs two distinct borrows.
use super::*;

fn drawn(name: &str) -> Value {
    let mut rows = checked(name);
    assert_eq!(rows.len(), 1);
    let r = rows.pop().unwrap();
    assert_eq!(r["decision"], "Inside", "{r}");
    assert!(r["proof"]["Ok"].is_object());
    r
}

#[test]
fn the_clone_has_an_owner_of_its_own_until_after_the_call() {
    let r = drawn("42/duplicate");
    let h = &r["values"]["Ok"];
    let p = &r["proof"]["Ok"]["loans"];
    let e = &h["events"];
    let s = &h["shared"];
    assert_eq!(e[1]["access"], json!({"kind":"Reserved","through":false}));
    assert_eq!(e[1]["source"]["slot"], 0);
    assert_eq!(e[2]["source"]["slot"], 0);
    assert_eq!(e[4]["args"], json!([{"From":2}]));
    assert_eq!(e[4]["result"], "String");
    assert_eq!(e[5]["op"], "Lend");
    assert_eq!(e[5]["value"], 4);
    assert_eq!(s["loans"]["5"]["receipt"], 4);
    assert!(s["loans"]["5"]["owner"].as_u64().unwrap() >= 2);
    assert_eq!(s["slices"], json!([5]));
    assert_eq!(e[7]["args"], json!([{"From":1},{"From":5}]));
    assert_eq!(e[8]["op"], "EndTemporary");
    assert_eq!(e[8]["value"], 4);
    assert_eq!(e[8]["dropped"], true);
    assert_eq!(e[9]["mode"], "Move");
    assert_eq!(e[9]["receipt"], 0);
    let ends = s["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    for (i, (issue, after)) in [(2, 3), (1, 6), (5, 6)].into_iter().enumerate() {
        assert_eq!(
            ends[i],
            json!({"issue":issue,"after":after,"by":{"Argument":{"operand":issue,"call":after+1}}})
        );
    }
    assert_eq!(p["issues"].as_object().unwrap().len(), 3);
    assert_eq!(p["activations"].as_object().unwrap().len(), 1);
    let reservation = p["issues"]["1"]["index"].as_u64().unwrap();
    assert_eq!(
        p["activations"][reservation.to_string()],
        p["ends"][1]["after"]
    );
    assert_eq!(p["ends"][2]["after"], p["ends"][1]["after"]);
    let owner = &p["temporaries"]["5"];
    assert!(owner["local"].is_number());
    assert_ne!(owner["created"], owner["dropped"]);
}

#[test]
fn numbering_includes_the_unused_strings_around_the_calls() {
    let r = drawn("42/two_temporaries");
    let h = &r["values"]["Ok"];
    let e = h["events"].as_array().unwrap();
    let drops = e
        .iter()
        .filter(|a| a["cause"] == "Discard" || a["op"] == "EndTemporary" && a["dropped"] == true)
        .collect::<Vec<_>>();
    assert_eq!(drops.len(), 4);
    for (i, k) in h["shared"]["slices"].as_array().unwrap().iter().enumerate() {
        let b = &e[k.as_u64().unwrap() as usize];
        assert_eq!(b["op"], "Lend");
        assert_eq!(b["value"], drops[i + 1]["value"]);
        let loan = &h["shared"]["loans"][k.to_string()];
        assert_eq!(loan["receipt"], b["value"]);
        assert!(loan["owner"].as_u64().unwrap() >= 3);
        assert_eq!(b["row"], 5 + i);
    }
    let proof = &r["proof"]["Ok"]["loans"];
    assert_eq!(proof["temporaries"].as_object().unwrap().len(), 2);
}

#[test]
fn neither_the_temporary_nor_its_address_can_be_named_at_a_gap() {
    let r = drawn("42/duplicate");
    let h = &r["values"]["Ok"];
    let src = include_str!("42/duplicate.rs");
    check_edit(src, h, 4, 0, "take", "s;", &[("E0382", 5, 4)]);
    check_edit(src, h, 5, 0, "exclusive", "&mut s;", &[]);
    check_edit(src, h, 5, 0, "take", "s;", &[("E0382", 6, 5)]);
    check_edit(src, h, 6, 0, "take", "s;", &[("E0382", 6, 5)]);
    check_edit(src, h, 6, 1, "take", "after;", &[]);

    let r = drawn("42/fresh_source");
    let h = &r["values"]["Ok"];
    let src = include_str!("42/fresh_source.rs");
    check_edit(src, h, 8, 0, "exclusive", "&mut target;", &[]);
    check_edit(src, h, 8, 1, "take", "source;", &[("E0382", 9, 8)]);
}

#[test]
fn an_inside_scope_drops_the_clone_before_the_source() {
    let r = drawn("42/scoped_clone");
    let h = &r["values"]["Ok"];
    let e = h["events"].as_array().unwrap();
    let mut drops = e
        .iter()
        .filter(|a| a["op"] == "Drop" || a["op"] == "EndTemporary" && a["dropped"] == true);
    let temp = drops.next().unwrap();
    assert_eq!(temp["op"], "EndTemporary");
    assert_eq!(temp["row"], 7);
    let local = drops.next().unwrap();
    assert_eq!(local["cause"], json!({"Exit":1}));
    assert_eq!(local["row"], 8);
    assert_eq!(drops.next().unwrap()["row"], 10);
    assert!(drops.next().is_none());
}

#[test]
fn temporary_addresses_end_after_direct_calls_including_a_tail() {
    let source = r#"
fn complete(mut s:String){s.push_str(&s.clone());}
fn same_line(mut s:String){s.push_str(&s.clone());s.push_str(&s.clone());}
fn grouped(mut s:String){s.push_str((&((s).clone())));}
fn through(r:&mut String){r.push_str(&r.clone());}
fn stored(s:String){let r=&s.clone();}
fn tail(mut s:String){s.push_str(&s.clone())}
fn pass(view:&str)->&str{view}
fn forwarded(mut s:String){s.push_str(pass(&s.clone()));}
fn sink(r:&str){}
fn ordinary(s:String){sink(&s.clone());}
fn other(mut s:String){s.push_str(&String::from("other"));}
"#;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("temporary.rs");
    std::fs::write(&file, source).unwrap();
    let rows = trace_path("checked", "temporary", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("complete", "Inside"),
            ("same_line", "Inside"),
            ("grouped", "Inside"),
            ("through", "Inside"),
            ("stored", "Outside"),
            ("tail", "Inside"),
            ("pass", "Inside"),
            ("forwarded", "Inside"),
            ("sink", "Inside"),
            ("ordinary", "Inside"),
            ("other", "Inside"),
        ]
    );
    let forwarded = &rows[7]["values"]["Ok"];
    let call = forwarded["events"]
        .as_array()
        .unwrap()
        .iter()
        .position(|e| e["definition"] == "pass")
        .unwrap();
    assert_eq!(forwarded["shared"]["results"][call.to_string()], json!([5]));
    let last = forwarded["shared"]["ends"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["issue"] == 5)
        .unwrap();
    assert!(last["after"].as_u64().unwrap() as usize > call);
    {
        let row = &rows[4];
        assert!(
            row["written"]["Err"].is_object() && row["lowered"]["Err"].is_object(),
            "{row}"
        );
    }
    let twice = &rows[1]["proof"]["Ok"]["loans"];
    assert_eq!(twice["temporaries"].as_object().unwrap().len(), 2);
    let through = &rows[3]["values"]["Ok"]["events"];
    assert_eq!(
        through[1]["access"],
        json!({"kind":"Reserved","through":true})
    );
    assert_eq!(
        through[2]["access"],
        json!({"kind":"Shared","through":true})
    );
    let page = output("page", "temporary", &file);
    for (member, record) in rows.iter().zip(page["inventory"].as_array().unwrap()) {
        assert_eq!(
            member["decision"] == "Inside",
            record["drawn"].as_bool().unwrap()
        );
        assert_ne!(record["notice"], "Unchecked");
    }
}
