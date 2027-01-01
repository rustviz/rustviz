//! Compare small edits that a student can make without changing
//! anything that follows. A child can protect more than one place.
use super::*;

fn histories_in(file: &str) -> Vec<Value> {
    let rows = checked(file);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{} in {file}", r["name"])
    }
    rows
}

fn line(h: &Value, op: &str, row: u64) -> usize {
    let mut hits = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .filter(|(_, e)| e["row"] == row && e["op"] == op);
    let id = hits.next().unwrap().0;
    assert!(hits.next().is_none());
    id
}

#[test]
fn typing_the_receiver_changes_a_move_to_a_reborrow() {
    let src = include_str!("17/handoff.rs");
    let rows = histories_in("17/handoff");
    let moved = &rows[0]["values"]["Ok"];
    let k = line(moved, "Read", 5);
    assert_eq!(moved["events"][k]["mode"], "Move");
    assert_eq!(gap(moved, 6)[1]["state"], json!({"Moved":k}));
    // This rustc points its secondary label at the later method
    // call. The independent instruction check above locates the
    // actual move. Also test the prefix without the method.
    check_edit(src, moved, 6, 1, "through.read", "&*r;", &[("E0382", 6, 7)]);
    let prefix = src.replacen("q.push_str(\"!\");", "", 1);
    check_edit(
        &prefix,
        moved,
        6,
        1,
        "through.read",
        "&*r;",
        &[("E0382", 6, 5)],
    );
    for (i, at) in [(1, 12), (2, 20)] {
        let h = &rows[i]["values"]["Ok"];
        let k = line(h, "Borrow", at);
        assert_eq!(
            h["events"][k]["access"],
            json!({"through":true,"kind":"Mutable"})
        );
        assert_eq!(gap(h, at + 1)[0]["demands"].as_array().unwrap().len(), 2);
        assert_eq!(gap(h, at + 1)[1]["demands"][0]["issue"], k);
        check_edit(
            src,
            h,
            at + 1,
            1,
            "through.read",
            "&*r;",
            &[("E0502", at + 1, at)],
        );
        check_edit(
            src,
            h,
            at + 1,
            1,
            "through.write",
            "&mut *r;",
            &[("E0499", at + 1, at)],
        );
        check_edit(src, h, at + 2, 1, "through.write", "&mut *r;", &[]);
        check_edit(src, h, at + 2, 2, "through.write", "&mut *q;", &[]);
        check_edit(
            src,
            h,
            at + 3,
            2,
            "through.write",
            "&mut *q;",
            &[("E0499", at + 2, at)],
        );
    }
    let single = &rows[4]["values"]["Ok"];
    let es = single["events"].as_array().unwrap();
    let i = es.iter().position(|e| e["mode"] == "Move").unwrap();
    assert_eq!(es[i + 1]["op"], "Unused");
    assert_eq!(es[i + 1]["value"], i);
    assert_eq!(single["shared"]["ends"][0]["after"], i);
    // A later attempted use of the spent pointer also tries to
    // extend the old loan over the read of x.
    check_edit(
        src,
        single,
        35,
        1,
        "read",
        "&r;",
        &[("E0382", 35, 33), ("E0503", 34, 32)],
    );
}

#[test]
fn read_permission_on_the_pointer_does_not_change_its_ancestors() {
    let rows = histories_in("17/keepers");
    let src = include_str!("17/keepers.rs");
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(gap(h, 7)[0]["demands"].as_array().unwrap().len(), 3);
    assert_eq!(gap(h, 7)[1]["demands"].as_array().unwrap().len(), 2);
    check_edit(src, h, 7, 0, "read", "&s;", &[("E0502", 7, 4)]);
    check_edit(src, h, 7, 1, "through.read", "&*pen;", &[]);
    check_edit(
        src,
        h,
        7,
        1,
        "through.write",
        "&mut *pen;",
        &[("E0502", 7, 5)],
    );
    check_edit(src, h, 8, 1, "through.write", "&mut *pen;", &[]);
    let h = &rows[3]["values"]["Ok"];
    let issue = line(h, "Borrow", 24);
    assert_eq!(h["events"][issue]["access"]["kind"], "Mutable");
    assert_eq!(
        h["shared"]["forwarded"][issue.to_string()][0]["kind"],
        "Shared"
    );
    check_edit(src, h, 25, 0, "read", "let n=x;", &[("E0503", 25, 24)]);
    check_edit(src, h, 26, 0, "read", "let n=x;", &[]);
    let h = &rows[5]["values"]["Ok"];
    check_edit(src, h, 41, 0, "read", "&v;", &[("E0502", 41, 39)]);
    check_edit(src, h, 41, 1, "through.read", "&*r;", &[]);
    check_edit(
        src,
        h,
        41,
        1,
        "through.write",
        "&mut *r;",
        &[("E0499", 41, 40)],
    );
    let h = &rows[6]["values"]["Ok"];
    for row in [48, 50] {
        let id = line(h, "Borrow", row);
        assert_eq!(
            h["shared"]["forwarded"][id.to_string()][0]["kind"],
            "Shared"
        );
    }
}

#[test]
fn each_pointer_has_its_own_storage_and_its_own_end() {
    let rows = histories_in("17/surviving");
    let src = include_str!("17/surviving.rs");
    let h = &rows[0]["values"]["Ok"];
    let close = line(h, "Retire", 8);
    let root = line(h, "Borrow", 6);
    let child = line(h, "Borrow", 7);
    assert_eq!(h["shared"]["loans"][child.to_string()]["parent"], root);
    let end = &h["shared"]["ends"][0];
    assert_eq!(end["issue"], child);
    assert_eq!(end["after"], close);
    let last = line(h, "Complete", 9);
    assert_eq!(end["by"], json!({"Storage":{"slot":2,"last":last}}));
    let actual = &rows[0]["proof"]["Ok"]["loans"]["ends"][0];
    assert!(actual["after"].is_array());
    assert_eq!(actual["after"], actual["before"]);
    assert_eq!(gap(h, 9)[0]["demands"][0]["issue"], root);
    check_edit(src, h, 9, 0, "read", "&s;", &[("E0502", 9, 6)]);
    check_edit(src, h, 9, 1, "through.write", "&mut *pen;", &[]);
    check_edit(src, h, 10, 0, "read", "&s;", &[]);
    for (i, row, stop) in [(3, 29, 28), (4, 36, 37)] {
        let h = &rows[i]["values"]["Ok"];
        let k = line(h, "Borrow", row - 1);
        let extra = &h["shared"]["forwarded"][k.to_string()][0];
        assert_eq!(extra["kind"], "Mutable");
        assert_eq!(extra["storage"]["last"], stop);
        check_edit(src, h, row, 0, "read", "&s;", &[("E0502", row, row - 1)]);
    }
    let h = &rows[6]["values"]["Ok"];
    assert_eq!(
        h["shared"]["ends"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["by"]["Storage"]["slot"] == 3)
            .count(),
        2
    );
    assert_eq!(gap(h, 57)[0]["demands"].as_array().unwrap().len(), 2);
}

#[test]
fn using_an_old_pointer_depends_on_its_entire_path() {
    let src = include_str!("17/obstacles.rs");
    let rows = histories_in("17/obstacles");
    let h = &rows[0]["values"]["Ok"];
    let x = line(h, "Borrow", 4);
    let k = line(h, "Read", 6);
    for (s, name) in [(1, "r"), (2, "q")] {
        assert_eq!(gap(h, 7)[s]["invalid"], json!({"Read":k}));
        check_edit(src, h, 6, s, "through.read", &format!("&*{name};"), &[]);
        check_edit(
            src,
            h,
            7,
            s,
            "through.read",
            &format!("&*{name};"),
            &[("E0503", 6, 4)],
        );
    }
    let q = line(h, "Write", 5);
    assert_eq!(h["shared"]["references"][q.to_string()]["ancestor"], x);
    let h = &rows[2]["values"]["Ok"];
    check_edit(
        src,
        h,
        20,
        1,
        "through.read",
        "&*pen;",
        &[("E0499", 19, 18)],
    );
    let h = &rows[3]["values"]["Ok"];
    check_edit(
        src,
        h,
        28,
        0,
        "assign",
        "pen=Box::leak(Box::new(String::new()));",
        &[],
    );
    check_edit(
        src,
        h,
        28,
        0,
        "exclusive",
        "&mut pen;",
        &[("E0499", 28, 27)],
    );
    check_edit(src, h, 30, 1, "through.read", "&*q;", &[("E0505", 29, 27)]);
    let h = &rows[4]["values"]["Ok"];
    check_edit(src, h, 36, 1, "through.read", "&*r;", &[("E0503", 35, 34)]);
}

#[test]
fn emptying_the_pointer_does_not_renew_the_installation_count() {
    let rows = membership(
        "one_receipt",
        r#"
fn twice(mut x:i32,mut y:i32){
    let mut p=&mut x;
    p;
    p=&mut y;
}
fn replacement(mut x:i32,mut y:i32){
    let mut p=&mut x;
    p=&mut y;
}
fn children(mut x:i32){
    let r=&mut x;
    let q=&mut *r;
    let t=&*q;
}
fn shadow(mut x:i32,mut y:i32){
    let r=&mut x;
    let r=&mut y;
}
fn discard(mut x:i32){ &mut x; }
fn masked(mut x:i32) ->i32{x+{let p=&mut x; 1}}
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("twice", "Outside"),
            ("replacement", "Outside"),
            ("children", "Inside"),
            ("shadow", "Inside"),
            ("discard", "Outside"),
            ("masked", "Outside")
        ]
    );
    for r in &rows[0..2] {
        assert_eq!(r["written"]["Err"]["reason"], "SecondReference");
        assert!(r["lowered"].get("Err").is_some());
    }
    assert_eq!(rows[5]["written"]["Err"]["reason"], "ChangedOperand");
}

#[test]
fn a_unit_tail_can_finish_before_its_temporary_base_dies() {
    let src = r#"#![allow(unused)]
fn put(s:&mut String) {}
fn through(mut s:String) {
    put(&mut s)
    // A statement here also ends the tail.
}
fn retained(mut s:String) {
    let q:&mut String;
    let answer = {
        q = &mut s
        // The private base has ended. The owner is still lent.
    };
    put(q);
}
fn implicit(mut x:i32) {
    let q;
    { let r=&mut x; q=&mut *r; }
    q;
}
"#;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("trailing.rs");
    std::fs::write(&path, src).unwrap();
    let rows = trace_path("checked", "trailing", &path);
    for r in &rows {
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    let through = &rows[1]["values"]["Ok"];
    check_edit(src, through, 5, 0, "read", "; &s;", &[]);
    let held = &rows[2]["values"]["Ok"];
    check_edit(src, held, 11, 0, "read", "; &s;", &[("E0502", 11, 10)]);
    check_edit(src, held, 11, 1, "through.read", "; &*q;", &[]);
    let issue = line(held, "Borrow", 10);
    assert_eq!(
        held["shared"]["forwarded"][issue.to_string()][0]["storage"]["last"],
        10
    );
    // Without a written type, dereferencing the unfilled q would
    // already fail inference. Borrow the slot itself before its
    // assignment, then the referent after it.
    let inferred = &rows[3]["values"]["Ok"];
    check_edit(src, inferred, 17, 1, "read", "&q;", &[("E0381", 17, 16)]);
    check_edit(src, inferred, 18, 1, "through.read", "&*q;", &[]);
}

#[test]
fn a_unit_tail_releases_its_loan_before_it_delivers_unit() {
    let src = include_str!("17/breaks.rs");
    let rows = histories_in("17/breaks");
    let h = &rows[3]["values"]["Ok"];
    let after = line(h, "Complete", 31);
    let receive = line(h, "Write", 33);
    assert!(after < receive);
    assert_eq!(h["shared"]["ends"][0]["after"], after);
    check_edit(src, h, 32, 0, "exclusive", "; &mut text;", &[]);
    let h = &rows[4]["values"]["Ok"];
    let returned = line(h, "Complete", 39);
    let waiting = line(h, "Borrow", 38);
    assert_eq!(h["shared"]["ends"][0]["after"], returned);
    assert_eq!(gap(h, 40)[1]["demands"][0]["issue"], waiting);
    check_edit(src, h, 40, 0, "through.write", "; &mut *s;", &[]);
    check_edit(
        src,
        h,
        40,
        1,
        "through.write",
        "; &mut *results;",
        &[("E0499", 40, 38)],
    );
    let h = &rows[5]["values"]["Ok"];
    let call = line(h, "Complete", 46);
    let delivery = line(h, "Return", 47);
    assert!(call < delivery);
    check_edit(src, h, 47, 0, "exclusive", "; &mut s;", &[]);
}

#[test]
fn a_mutable_loan_meets_the_read_and_a_shared_loan_meets_the_store() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("updates.rs");
    let mut source = String::from("#![allow(unused)]\n");
    let mut cases = vec![];
    for (target, prefix, place, write) in [
        ("owner", "", "price", "Write"),
        ("referent", "&mut ", "*price", "Store"),
    ] {
        for ty in ["i32", "u32", "f64"] {
            for (name, op) in [
                ("add", "+"),
                ("subtract", "-"),
                ("multiply", "*"),
                ("divide", "/"),
                ("remainder", "%"),
            ] {
                for (loan, borrow) in [("shared", "&"), ("mutable", "&mut ")] {
                    let name = format!("{target}_{name}_{ty}_{loan}");
                    let update = source.lines().count() as u64 + 3;
                    source.push_str(&format!(
                    "fn {name}(mut price: {prefix}{ty}, by: {ty}) {{\n    let old = {borrow}{place};\n    {place} {op}= by;\n    let new = {place};\n}}\n"
                ));
                    cases.push((name, update, loan, write));
                }
            }
        }
    }
    std::fs::write(&path, source).unwrap();
    let on = output_with("checked", "updates", &path, &["-Coverflow-checks=on"]);
    let off = output_with("checked", "updates", &path, &["-Coverflow-checks=off"]);
    for records in [&on, &off] {
        assert_eq!(records.as_array().unwrap().len(), cases.len());
    }
    for (i, (name, update, loan, write)) in cases.into_iter().enumerate() {
        for records in [&on, &off] {
            assert_eq!(records[i]["name"], name);
            assert_eq!(records[i]["decision"], "Inside", "{name}");
            assert!(records[i]["proof"]["Ok"].is_object(), "{name}");
        }
        assert_eq!(on[i]["values"], off[i]["values"], "{name}");
        let h = &on[i]["values"]["Ok"];
        let store = line(h, write, update);
        let loss = if loan == "mutable" {
            json!({"Update":store})
        } else {
            json!({"Replace":store})
        };
        assert!(gap(h, update)[2]["invalid"].is_null());
        assert_eq!(gap(h, update + 1)[2]["invalid"], loss, "{name}");
    }
}

#[test]
fn the_right_operand_can_be_the_earliest_access() {
    let rows = histories_in("17/updates");
    let h = &rows[3]["values"]["Ok"];
    let store = line(h, "Write", 23);
    assert_eq!(h["events"][store - 3]["mode"], "Copy");
    assert_eq!(h["events"][store - 2]["mode"], "Update");
    assert_eq!(gap(h, 24)[1]["invalid"], json!({"Read": store - 3}));
}
