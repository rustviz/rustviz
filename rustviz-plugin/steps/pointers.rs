//! One more region edge need not create a new restriction.
//! Compare each case at its use and at the next editable line.
use super::*;

fn examples(name: &str) -> Vec<Value> {
    let rows = checked(name);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{} in {name}", r["name"]);
    }
    rows
}

fn unique(h: &Value, op: &str, line: u64) -> usize {
    let mut hits = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, e)| e["op"] == op && e["row"] == line);
    let (id, _) = hits.next().unwrap();
    assert!(hits.next().is_none());
    id
}

#[test]
fn sharing_a_reader_keeps_the_existing_loan() {
    let rows = examples("19/same_place");
    let src = include_str!("19/same_place.rs");
    for (n, count) in [(0, 1), (1, 2)] {
        let h = &rows[n]["values"]["Ok"];
        let proof = &rows[n]["proof"]["Ok"]["loans"];
        assert_eq!(proof["reborrows"].as_object().unwrap().len(), 1);
        assert_eq!(proof["issues"].as_object().unwrap().len(), count);
        assert_eq!(h["shared"]["loans"].as_object().unwrap().len(), count);
        assert_eq!(
            h["shared"]["references"]["5"]["origin"],
            json!({"Issue":if n==0 {1} else {4}})
        );
        assert_eq!(h["events"][7]["op"], "Load");
        // In both programs q has its last use at the load.
        // Only the second continues to use r, for the store.
        let ends = h["shared"]["ends"].as_array().unwrap();
        assert_eq!(ends.len(), count);
        assert_eq!(ends[0]["issue"], if n == 0 { 1 } else { 4 });
        assert_eq!(ends[0]["after"], 7);
        if n == 1 {
            assert_eq!(h["events"][11]["op"], "Store");
            assert_eq!(ends[1]["issue"], 1);
            assert_eq!(ends[1]["after"], 11);
        }
    }
    let a = &rows[0]["values"]["Ok"];
    assert_eq!(a["events"][4]["mode"], "Share");
    assert_eq!(gap(a, 6)[0]["demands"].as_array().unwrap().len(), 1);
    check_edit(src, a, 6, 0, "read", "let fresh=x;", &[]);
    check_edit(src, a, 7, 0, "exclusive", "&mut x;", &[]);
    let b = &rows[1]["values"]["Ok"];
    assert_eq!(
        b["events"][4]["access"],
        json!({"through":true,"kind":"Shared"})
    );
    check_edit(
        src,
        b,
        14,
        1,
        "through.write",
        "&mut *r;",
        &[("E0502", 14, 13)],
    );
    check_edit(src, b, 15, 1, "through.write", "&mut *r;", &[]);
    let copies = &rows[3]["values"]["Ok"];
    assert_eq!(copies["events"][4]["mode"], "Copy");
    assert_eq!(copies["events"][7]["mode"], "Share");
    let show = unique(copies, "Call", 28);
    let input = unique(copies, "Read", 28);
    assert_eq!(
        copies["shared"]["arguments"][input.to_string()],
        json!({"issues":[1],"call":show})
    );
}

#[test]
fn a_method_gets_a_shared_address_or_a_new_loan() {
    let rows = examples("19/receivers");
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(h["events"][1]["mode"], "Share");
    assert_eq!(h["shared"]["loans"], json!({}));
    let p = &rows[0]["proof"]["Ok"]["loans"];
    assert_eq!(p["reborrows"].as_object().unwrap().len(), 1);
    assert_eq!(p["formals"].as_array().unwrap().len(), 1);
    let change = &rows[1]["values"]["Ok"];
    for (line, kind) in [(8, "Reserved"), (9, "Shared")] {
        let k = unique(change, "Borrow", line);
        assert_eq!(
            change["events"][k]["access"],
            json!({"through":true,"kind":kind})
        );
    }
    let say = &rows[2]["values"]["Ok"];
    let view = unique(say, "Borrow", 14);
    let read = unique(say, "Read", 15);
    assert_eq!(
        say["shared"]["arguments"][read.to_string()]["issues"],
        json!([view])
    );
    assert_eq!(gap(say, 15)[1]["through"]["write"], false);
    assert_eq!(gap(say, 16)[1]["through"]["write"], true);
    let copy = &rows[3]["values"]["Ok"];
    for line in [21, 22] {
        let k = unique(copy, "Read", line);
        assert_eq!(copy["events"][k]["mode"], "Share");
    }
    let vector = &rows[4]["proof"]["Ok"]["loans"];
    assert_eq!(vector["activations"].as_object().unwrap().len(), 2);

    // The first & in each receiver takes a public loan. Only
    // the outer adjustment gets to choose the method's formal.
    let written = &rows[6]["values"]["Ok"];
    let addr = unique(written, "Borrow", 38);
    assert!(written["events"][addr].get("access").is_none());
    for (line, forwarded) in [(39, "Shared"), (40, "Reserved")] {
        let k = unique(written, "Borrow", line);
        assert_eq!(written["events"][k]["access"]["kind"], "Mutable");
        assert_eq!(
            written["shared"]["forwarded"][k.to_string()][0]["kind"],
            forwarded
        );
    }
    let again = &rows[7]["values"]["Ok"];
    for (line, kind) in [(44, "Shared"), (45, "Mutable")] {
        let k = unique(again, "Borrow", line);
        assert_eq!(
            again["events"][k]["access"],
            json!({"through":true,"kind":kind})
        );
    }
}

#[test]
fn printing_a_writer_borrows_the_slot_and_keeps_its_ancestors() {
    let rows = examples("19/speak");
    let h = &rows[0]["values"]["Ok"];
    let addr = unique(h, "Borrow", 6);
    let done = unique(h, "Complete", 6);
    assert_eq!(h["events"][addr]["source"]["slot"], 1);
    assert!(h["events"][addr].get("access").is_none());
    assert_eq!(
        h["shared"]["arguments"][addr.to_string()]["issues"],
        json!([addr, 1])
    );
    assert_eq!(h["shared"]["ends"].as_array().unwrap().len(), 2);
    assert!(h["shared"]["ends"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["after"] == done));
    assert_eq!(gap(h, 6)[0]["read"], false);
    assert_eq!(gap(h, 7)[0]["read"], true);
    assert!(h["shared"].get("writable").is_none());
    let wait = &rows[3]["values"]["Ok"];
    let reservation = unique(wait, "Borrow", 24);
    let src = include_str!("19/speak.rs");
    for line in [25, 26] {
        check_edit(src, wait, line, 0, "read", "let _ = &r;", &[]);
        check_edit(src, wait, line, 0, "through.read", "let _ = &*r;", &[]);
        let g = &gap(wait, line)[0];
        assert_eq!(g["through"], json!({"read":true,"write":false}));
        assert_eq!(g["demands"][0]["issue"], reservation);
    }
    for (n, line) in [(4, 33), (5, 41)] {
        let chain = &rows[n]["values"]["Ok"];
        let print = unique(chain, "Borrow", line);
        let child = unique(chain, "Borrow", line - 1);
        let end = unique(chain, "Complete", line);
        assert_eq!(
            chain["shared"]["arguments"][print.to_string()]["issues"],
            json!([print, child])
        );
        let all = chain["shared"]["ends"].as_array().unwrap();
        assert_eq!(all.len(), 3);
        assert!(all.iter().all(|k| k["after"] == end));
    }
}

#[test]
fn a_braced_let_installs_after_the_close() {
    let rows = examples("19/handoffs");
    for (n, line) in [(0, 5), (1, 12), (2, 21), (3, 30), (4, 39)] {
        let h = &rows[n]["values"]["Ok"];
        let source = unique(h, if n == 0 { "Read" } else { "Borrow" }, line);
        let into = unique(h, "Write", line + 1);
        let read = unique(h, "Inspect", line + 1);
        assert_eq!(h["events"][into]["input"], json!({"From":source}));
        assert_eq!(h["events"][read]["receipt"], into);
        assert_eq!(h["events"][into]["target"]["slot"], 1);
        let forwards = h["shared"]["forwarded"][source.to_string()]
            .as_array()
            .unwrap();
        assert_eq!(forwards.last().unwrap()["kind"], "Mutable");
        assert_eq!(forwards.last().unwrap()["cut"], into);
        assert_eq!(forwards.last().unwrap()["storage"]["last"], line + 1);
        let proof = &rows[n]["proof"]["Ok"]["loans"];
        assert_eq!(
            proof["forwarded"][source.to_string()]
                .as_array()
                .unwrap()
                .len(),
            forwards.len()
        );
        if n >= 2 {
            let retired = unique(h, "Retire", line + 1);
            assert!(source < retired && retired < into);
            assert_eq!(h["shared"]["ends"][0]["issue"], source);
            assert_eq!(h["shared"]["ends"][0]["after"], retired);
            assert!(h["shared"]["ends"][1]["after"].as_u64().unwrap() > read as u64);
            if n == 4 {
                let drop = unique(h, "Drop", line + 1);
                assert!(source < drop && drop < retired);
            }
        }
    }
    let src = include_str!("19/handoffs.rs");
    let moved = &rows[0]["values"]["Ok"];
    assert_eq!(moved["events"][1]["mode"], "Move");
    assert_eq!(moved["shared"]["loans"], json!({}));
    assert_eq!(gap(moved, 7)[0]["state"], json!({"Moved":1}));
    let lent = &rows[1]["values"]["Ok"];
    assert_eq!(lent["events"][1]["access"]["kind"], "Mutable");
    assert_eq!(gap(lent, 14)[0]["state"], json!({"Full":0}));
    check_edit(
        src,
        lent,
        14,
        0,
        "through.read",
        "&*r;",
        &[("E0502", 14, 12)],
    );
    check_edit(src, lent, 15, 0, "through.write", "&mut *r;", &[]);
}

#[test]
fn only_a_direct_reservation_permits_the_later_read() {
    let rows = examples("19/braces");
    let src = include_str!("19/braces.rs");
    for (n, mode, at) in [(1, "Reserved", 8), (2, "Mutable", 14)] {
        let h = &rows[n]["values"]["Ok"];
        let proof = &rows[n]["proof"]["Ok"]["loans"];
        let arg = unique(h, "Borrow", at);
        assert_eq!(h["events"][arg]["access"]["kind"], mode);
        assert_eq!(
            gap(h, at + 1)[0]["through"],
            json!({"read":n==1,"write":false})
        );
        let issue = if n == 1 {
            assert!(h["shared"].get("forwarded").is_none());
            &proof["issues"][arg.to_string()]
        } else {
            assert_eq!(
                h["shared"]["forwarded"][arg.to_string()][0]["kind"],
                "Reserved"
            );
            &proof["forwarded"][arg.to_string()][0]
        };
        let index = issue["index"].as_u64().unwrap();
        let activations = proof["activations"].as_object().unwrap();
        assert_eq!(activations.len(), 1);
        assert!(activations[&index.to_string()].is_array());
    }
    check_edit(
        src,
        &rows[1]["values"]["Ok"],
        9,
        0,
        "through.read",
        "let n=*r;",
        &[],
    );
    check_edit(
        src,
        &rows[2]["values"]["Ok"],
        15,
        0,
        "through.read",
        "let n=*r;",
        &[("E0503", 15, 14)],
    );
    let local = &rows[4]["values"]["Ok"];
    let starts = unique(local, "Borrow", 28);
    let child = unique(local, "Borrow", 29);
    let retire = unique(local, "Retire", 30);
    let finish = unique(local, "Complete", 32);
    let ends = &local["shared"]["ends"];
    assert_eq!(ends[0]["issue"], child);
    assert_eq!(ends[0]["after"], retire);
    assert_eq!(ends[1]["issue"], starts);
    assert_eq!(ends[1]["after"], finish);
    assert_eq!(
        local["shared"]["forwarded"][child.to_string()][0]["cut"],
        retire + 1
    );
    assert_eq!(gap(local, 31).as_array().unwrap().len(), 1);
    assert_eq!(gap(local, 31)[0]["demands"][0]["issue"], starts);
    assert_eq!(gap(local, 33)[0]["exclusive"], true);
}

#[test]
fn a_long_private_chain_has_a_limit_of_its_own() {
    // Each intermediate link can reach just its own destination
    // and the later ones. There are 1 + ... + 24 such pairs. Blank
    // lines make the source height dominate the instruction count.
    for blanks in [2_000, 3_996, 3_997] {
        let src = format!(
            "fn before() {{}}\nfn outer(r:&mut i32){{\nlet q={0}r{1};\n{2}*q=0;\n}}\nfn after() {{}}\n",
            "{".repeat(24), "}".repeat(24), "\n".repeat(blanks)
        );
        let rows = membership("nested_pointer", &src);
        let length = blanks + 4;
        let expected = if length > 4_000 { "TooLarge" } else { "Inside" };
        assert_eq!(
            ledger(&rows),
            [
                ("before", "Inside"),
                ("outer", expected),
                ("after", "Inside")
            ]
        );
        let row = &rows[1];
        assert_eq!(row["lowered"]["Ok"]["size"]["rows"], length);
        if expected == "TooLarge" {
            assert_eq!(row["dimension"], "ancestry");
            assert_eq!(row["limit"], 1_200_000);
            assert_eq!(row["measured"], 24 * 25 / 2 * length);
        }
    }
}

#[test]
fn earlier_shared_loans_leave_before_activation() {
    let examples = examples("19/activation");
    for (index, slots, count) in [
        (0, vec![1], 1),
        (1, vec![1, 2], 2),
        (2, vec![1, 2], 1),
        (3, vec![1], 1),
        (4, vec![], 0),
        (5, vec![], 0),
    ] {
        let r = &examples[index];
        let h = &r["values"]["Ok"];
        let loans = &r["proof"]["Ok"]["loans"];
        let reserve = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .position(|e| e["access"]["kind"] == "Reserved")
            .unwrap();
        let issue = loans["issues"][reserve.to_string()]["index"]
            .as_u64()
            .unwrap();
        assert!(loans["activations"][issue.to_string()].is_array());
        let s = &h["shared"];
        if slots.is_empty() {
            assert!(s.get("at_reservation").is_none());
            continue;
        }
        let receipts = s["at_reservation"][reserve.to_string()].as_array().unwrap();
        let mut earlier = std::collections::BTreeSet::new();
        let holders = receipts
            .iter()
            .map(|demand| {
                let holder = &demand["by"]["Named"];
                let id = holder["receipt"].as_u64().unwrap();
                let value = &s["references"][id.to_string()];
                assert_eq!(value["slot"], holder["slot"]);
                assert_eq!(value["origin"]["Issue"], demand["issue"]);
                let old = value["origin"]["Issue"].as_u64().unwrap();
                assert!(old < id && id < reserve as u64);
                earlier.insert(old);
                value["slot"].as_u64().unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(holders, slots);
        assert_eq!(earlier.len(), count);
        let call = s["arguments"][reserve.to_string()]["call"]
            .as_u64()
            .unwrap();
        for k in earlier {
            let end = s["ends"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["issue"] == k)
                .unwrap();
            let after = end["after"].as_u64().unwrap();
            assert!((reserve as u64) < after && after < call - 1);
        }
    }
    let src = include_str!("19/activation.rs");
    let later = &examples[5]["values"]["Ok"];
    for row in [34, 35] {
        check_edit(src, later, row, 0, "read", "let _ = &v;", &[]);
    }
    let one = &examples[0]["values"]["Ok"];
    check_edit(src, one, 5, 0, "exclusive", "&mut v;", &[("E0502", 5, 4)]);
    check_edit(src, one, 6, 1, "read", "r.len();", &[("E0502", 5, 4)]);
    check_edit(src, one, 6, 0, "exclusive", "&mut v;", &[]);
}
