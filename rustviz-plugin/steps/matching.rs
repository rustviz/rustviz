//! Recover selectors, written order and real compiler edits from the
//! public result. Empty alternatives are intentionally observable.
use super::*;

fn selectors(h: &Value) -> Vec<Value> {
    h["turns"][0]["fork"]["arms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["label"]["Case"]["selector"].clone())
        .collect()
}

#[test]
fn a_tag_read_keeps_the_same_receipt_for_the_consumer() {
    let rows = checked("22/order_of_arms");
    let ways = rows[2]["values"]["Ok"].as_array().unwrap();
    assert_eq!(ways.len(), 3);
    for (index, path) in ways.iter().enumerate() {
        let h = &path["value"];
        assert_eq!(selectors(h), [1, 2, 0].map(|n| json!({"Variant":n})));
        let events = h["events"].as_array().unwrap();
        let input = h["turns"][0]["input"]["From"].as_u64().unwrap() as usize;
        assert_eq!(events[input]["mode"], "Discriminant");
        assert_eq!(events[input]["receipt"], 0);
        let uses = events
            .iter()
            .filter(|e| e["op"] == "Read" && e["mode"] == "Move")
            .map(|e| e["receipt"].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(uses, [vec![2, 0], vec![0], vec![1, 0]][index]);
        let g = gap(h, 12);
        assert_eq!(g[0]["read"], true);
        assert_eq!(g[0]["take"], false);
        assert_eq!(g[1]["read"], false);
        assert_eq!(g[2]["read"], false);
        let drops = events
            .iter()
            .filter_map(|e| e["cause"]["Exit"].as_u64())
            .collect::<Vec<_>>();
        assert_eq!(drops, [vec![1], vec![2, 1], vec![2]][index]);
    }
}

#[test]
fn all_ordinary_arms_even_behind_a_constant_subject() {
    let rows = checked("22/within");
    let words = rows[2]["values"]["Ok"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p["via"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["arm"].as_u64().unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        words,
        [vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1], vec![2]]
    );
    let r = &rows[3]["values"]["Ok"];
    assert_eq!(r.as_array().unwrap().len(), 2);
    for (index, p) in r.as_array().unwrap().iter().enumerate() {
        let h = &p["value"];
        assert_eq!(selectors(h), [json!({"Bits":"1"}), json!("Rest")]);
        assert_eq!(gap(h, 22)[0]["read"], false);
        assert_eq!(
            h["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["op"] == "Drop"),
            index == 1
        );
    }
}

#[test]
fn the_case_is_a_typed_value_including_the_sign() {
    let rows = checked("22/numbers_and_letters");
    for (i, expected) in [(1, vec!["ff", "c"]), (2, vec!["3bb", "a"]), (3, vec!["23"])] {
        let mut want = expected
            .into_iter()
            .map(|bits| json!({"Bits":bits}))
            .collect::<Vec<_>>();
        want.push(json!("Rest"));
        assert_eq!(selectors(&rows[i]["values"]["Ok"][0]["value"]), want);
    }
    let d = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let f = d.path().join("representations.rs");
    std::fs::write(
        &f,
        r#"
#[repr(i8)]
enum Code { Left = 0, Right = -12, Both = 17 }
fn signed(k:Code) { match k { Code::Right=>(), Code::Both=>(), Code::Left=>() } }
fn biggest(k:u128) { match k { 340282366920938463463374607431768211455=>(), _=>() } }
fn smallest(k:i128) { match k { -170141183460469231731687303715884105728=>(), _=>() } }
fn aliases(k:u8) { match k { b'A'=>(), 65=>(), _=>() } }
fn nine(k:u8) { match k { 0=>(),1=>(),2=>(),3=>(),4=>(),5=>(),6=>(),7=>(),_=>() } }
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "representations", &f);
    assert_eq!(
        ledger(&rows),
        [
            ("signed", "Inside"),
            ("biggest", "Inside"),
            ("smallest", "Inside"),
            ("aliases", "Outside"),
            ("nine", "TooLarge")
        ]
    );
    for row in &rows[..3] {
        branches::family(row);
    }
    let values = |i: usize| selectors(&rows[i]["values"]["Ok"][0]["value"]);
    assert_eq!(values(0), [1, 2, 0].map(|n| json!({"Variant":n})));
    assert_eq!(values(1)[0], json!({"Bits":format!("{:x}",u128::MAX)}));
    assert_eq!(values(2)[0], json!({"Bits":format!("{:x}",i128::MIN)}));
    assert_eq!(rows[4]["dimension"], "lanes");
}

#[test]
fn a_mention_alone_is_no_read_and_a_guard_still_changes_the_rule() {
    let rows = checked("22/mention");
    assert_eq!(
        ledger(&rows),
        [
            ("take", "Inside"),
            ("first", "Inside"),
            ("mention", "Inside"),
            ("shadow", "Outside"),
            ("guard", "Outside"),
            ("last", "Inside")
        ]
    );
    let h = &rows[2]["values"]["Ok"];
    assert_eq!(h["events"][2]["op"], "Mention");
    assert_eq!(h["events"][2]["source"]["slot"], 1);
    assert!(h["events"][2]["receipt"].is_null());
    assert_eq!(gap(h, 10)[1]["read"], false);
    assert_eq!(gap(h, 10)[1]["assign"], true);
    let rows = membership(
        "mixed_patterns",
        r#"
enum Packet{Data(String),Empty}
fn by_name(p:Packet){match p{Packet::Data(x)=>{}, Packet::Empty=>{}}}
fn or(k:u8){match k{1|2=>(),_=>()}}
fn interval(k:u8){match k{1..=3=>(),_=>()}}
fn shadowed(b:bool){match b{true=>(),false=>(),_=>()}}
fn through(k:u8){match k{0=>{},_=>{}}}
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("by_name", "Inside"),
            ("or", "Outside"),
            ("interval", "Outside"),
            ("shadowed", "Outside"),
            ("through", "Inside")
        ]
    );
}

#[test]
fn a_discriminant_only_blocks_taking_the_value_until_its_last_read() {
    let rows = checked("22/remaining");
    let paths = rows[3]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 4);
    for path in paths {
        for line in 21..=24 {
            let answer = &gap(&path["value"], line)[0];
            assert_eq!(answer["state"]["Full"], 0);
            assert_eq!(answer["take"], line >= 23);
            assert_eq!(answer["read"], true);
            assert_eq!(answer["exclusive"], true);
            assert_eq!(answer["assign"], true);
        }
    }
    let original = include_str!("22/remaining.rs");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("edits.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    for line in 21..=24 {
        for (q, stmt) in [
            ("take", ";take(s);"),
            ("assign", ";s=None;"),
            ("read", ";let _=&s;"),
            ("exclusive", ";let _=&mut s;"),
        ] {
            let mut lines = original.lines().collect::<Vec<_>>();
            lines.insert(line - 1, stmt);
            std::fs::write(&file, lines.join("\n")).unwrap();
            let trial = Command::new(&rustc)
                .args([
                    EDITION,
                    "--crate-type=lib",
                    "--emit=metadata",
                    "--color=never",
                    "--out-dir",
                ])
                .arg(dir.path())
                .arg(&file)
                .output()
                .unwrap();
            let expected = gap(&paths[0]["value"], line as u64)[0][q]
                .as_bool()
                .unwrap();
            let err = String::from_utf8_lossy(&trial.stderr);
            assert_eq!(trial.status.success(), expected, "L{line} {q} {err}");
            if !expected {
                assert!(err.contains("E0382"), "{err}");
            }
        }
    }
}

#[test]
fn an_edit_can_join_two_frontier_points_in_the_same_block() {
    let items = checked("24/redirect");
    for (i, row) in [(0, 7), (1, 14)] {
        let r = &items[i];
        let histories = r["values"]["Ok"].as_array().unwrap();
        let proofs = r["proof"]["Ok"].as_array().unwrap();
        assert_eq!(histories.len(), 3);
        let mut points = std::collections::BTreeSet::new();
        for (j, (v, p)) in histories.iter().zip(proofs).take(2).enumerate() {
            let h = &v["value"];
            let z = &gap(h, row)[1];
            assert_eq!(z["read"], false);
            assert_eq!(z["assign"], false);
            assert_eq!(z["state"].get("Full").is_some(), j == 0);
            let index = h["gaps"]
                .as_array()
                .unwrap()
                .iter()
                .position(|g| g["first"] == row)
                .unwrap();
            let cut = &p["value"]["cuts"][index];
            points.insert(cut.to_string());
        }
        assert_eq!(points.len(), if i == 0 { 2 } else { 1 });
    }
    let h = &items[2]["values"]["Ok"][0]["value"];
    assert_eq!(gap(h, 19)[0]["read"], true);
    assert_eq!(gap(h, 19)[1]["read"], true);
}

#[test]
fn the_key_alone_does_not_admit_a_named_constant() {
    let rows = checked("24/anchors");
    assert_eq!(
        ledger(&rows),
        [
            ("literal", "Inside"),
            ("constant", "Outside"),
            ("minus", "Inside")
        ]
    );
    for (k, form) in [(0, "Case"), (2, "Let")] {
        let h = &rows[k]["values"]["Ok"][0]["value"];
        let label = &h["turns"][0]["fork"]["arms"][0]["label"][form];
        assert_eq!(label["selector"]["Bits"], "ff");
        let p = &label["pattern"];
        let offsets = p["start"].as_u64().unwrap() as usize..p["end"].as_u64().unwrap() as usize;
        assert_eq!(&include_str!("24/anchors.rs")[offsets], "-1");
    }
}
