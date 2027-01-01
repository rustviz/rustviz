//! A receipt identifies the pointer that is used. A different
//! reaching definition identifies the contents seen through it.
use super::*;

fn histories_in(file: &str) -> Vec<Value> {
    checked(file)
        .into_iter()
        .map(|mut r| {
            assert_eq!(r["decision"], "Inside", "{}", r["name"]);
            r["values"]["Ok"].take()
        })
        .collect()
}

#[test]
fn replacement_preserves_the_pointer_and_closes_the_right_value() {
    let h = histories_in("18/through");
    let x = &h[0];
    assert_eq!(
        &ops(x)[5..8],
        &[("Read", 5), ("DropThrough", 5), ("Store", 5)]
    );
    assert_eq!(x["events"][5]["mode"], "Move");
    for k in [6, 7] {
        assert_eq!(x["events"][k]["receipt"], 3);
        assert_eq!(x["events"][k]["target"]["slot"], 2);
    }
    assert_eq!(gap(x, 6)[0]["state"], json!({"Full":0}));
    assert_eq!(gap(x, 6)[2]["state"], json!({"Full":3}));
    assert_eq!(gap(x, 6)[1]["state"], json!({"Moved":5}));
    assert_eq!(x["events"][11]["receipt"], 0);
    assert_eq!(
        x["shared"]["writable"],
        json!({"10":[{"root":0,"since":7}]})
    );
    assert_eq!(
        x["shared"]["contents"],
        json!({
            "6":{"root":0,"since":0}, "7":{"root":0,"since":0}, "11":{"root":0,"since":10}
        })
    );
    let twice = &h[2];
    assert_eq!(twice["events"][9]["receipt"], 6);
    assert_eq!(twice["events"][12]["receipt"], 3);
    assert_eq!(twice["events"][16]["value"], 0);
    for (k, since) in [(9, 0), (10, 0), (12, 10), (13, 10), (16, 13)] {
        assert_eq!(
            twice["shared"]["contents"][k.to_string()],
            json!({"root":0,"since":since})
        );
    }
    // Inner x supplies a move to outer x. Ticket also moves,
    // but the previous Ticket needs no destruction.
    assert_eq!(h[3]["events"][7]["source"]["slot"], 3);
    assert_eq!(h[3]["shared"]["contents"]["9"]["root"], 0);
    assert_eq!(&ops(&h[4])[2..], &[("Read", 34), ("Store", 34)]);
    assert_eq!(h[4]["events"][2]["mode"], "Move");
}

#[test]
fn a_call_can_change_the_value_about_to_drop() {
    let h = histories_in("18/filling");
    assert_eq!(
        &ops(&h[0])[6..9],
        &[("Build", 5), ("DropThrough", 5), ("Store", 5)]
    );
    assert_eq!(
        &ops(&h[1])[4..],
        &[("DropThrough", 10), ("Build", 10), ("Store", 10)]
    );
    assert_eq!(
        &ops(&h[2])[1..],
        &[("Build", 14), ("DropThrough", 14), ("Store", 14)]
    );
    let x = &h[4];
    assert_eq!(
        &ops(x)[4..9],
        &[
            ("Borrow", 24),
            ("Complete", 24),
            ("Call", 24),
            ("DropThrough", 24),
            ("Store", 24)
        ]
    );
    assert_eq!(x["shared"]["ends"][0]["after"], 5);
    assert_eq!(x["shared"]["writable"], json!({"6":[{"root":0,"since":0}]}));
    assert_eq!(
        x["shared"]["contents"],
        json!({
            "7":{"root":0,"since":6}, "8":{"root":0,"since":6}, "10":{"root":0,"since":8}
        })
    );
    assert_eq!(h[5]["events"][7]["target"]["slot"], 2);
    assert_eq!(h[5]["shared"]["contents"]["7"], json!({"root":0,"since":0}));
}

#[test]
fn an_update_reads_after_its_argument() {
    let h = histories_in("18/stars");
    let after = &h[4];
    let before = &h[5];
    assert_eq!(after["events"][4]["op"], "Load");
    assert_eq!(after["events"][4]["implicit"], true);
    assert_eq!(after["shared"]["contents"]["4"]["since"], 3);
    assert_eq!(before["events"][1]["op"], "Load");
    assert_eq!(before["events"][1]["implicit"], false);
    assert_eq!(before["shared"]["contents"]["1"]["since"], 0);
    for (x, k) in [(after, 3), (before, 4)] {
        assert_eq!(x["events"][k]["op"], "Call");
        assert_eq!(x["shared"]["contents"]["6"]["since"], k);
    }
    // The same target can be read several times by an overflow
    // or division guard. Each written access still has one date.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("op.rs");
    std::fs::write(
        &src,
        "fn f(x:&mut i32,y:&i32){ *x+=*y; *x/=*y; *x*=*y; *x%=*y; }",
    )
    .unwrap();
    let mut histories = vec![];
    for flag in ["-Coverflow-checks=yes", "-Coverflow-checks=no"] {
        let rows = output_with("checked", "op", &src, &[flag]);
        assert_eq!(rows[0]["decision"], "Inside", "{flag}");
        assert!(rows[0]["proof"]["Ok"].is_object(), "{flag}");
        let x = &rows[0]["values"]["Ok"];
        assert_eq!(ops(x).iter().filter(|(op, _)| *op == "Load").count(), 8);
        histories.push(x.clone());
    }
    assert_eq!(histories[0], histories[1]);
}

#[test]
fn the_end_of_a_loan_and_the_last_opportunity_to_use_its_pointer_differ() {
    let src = include_str!("18/sequence.rs");
    let h = histories_in("18/sequence");
    let x = &h[0];
    check_edit(
        src,
        x,
        6,
        1,
        "through.read",
        "let t=*r;",
        &[("E0503", 6, 5)],
    );
    check_edit(src, x, 6, 1, "through.write", "*r=1;", &[("E0506", 6, 5)]);
    check_edit(src, x, 6, 2, "through.write", "*q+=1;", &[]);
    check_edit(src, x, 7, 1, "through.write", "*r=2;", &[]);
    check_edit(src, x, 7, 2, "through.write", "*q=3;", &[]);
    check_edit(src, x, 7, 0, "read", "let t=x;", &[("E0503", 7, 4)]);
    check_edit(src, x, 8, 0, "read", "let t=x;", &[]);
    check_edit(src, x, 8, 1, "through.write", "*r=4;", &[]);
    check_edit(
        src,
        x,
        8,
        2,
        "through.read",
        "let t=*q;",
        &[("E0503", 7, 5)],
    );
    check_edit(
        src,
        x,
        9,
        1,
        "through.read",
        "let t=*r;",
        &[("E0503", 8, 4)],
    );
    let both = &h[1];
    assert_eq!(both["shared"]["ends"][0]["after"], 4);
    assert_eq!(both["events"][4]["source"]["slot"], 1);
    assert_eq!(both["events"][5]["source"]["slot"], 0);
    let last = &h[3];
    assert_eq!(last["events"][4]["access"]["kind"], "Reserved");
    assert_eq!(last["shared"]["ends"][0]["after"], 5);
    check_edit(src, last, 23, 0, "through.read", "let t=*r;", &[]);
    check_edit(
        src,
        last,
        23,
        0,
        "through.write",
        "*r=3;",
        &[("E0506", 23, 22)],
    );
    let old = &h[5];
    check_edit(src, old, 35, 1, "assign", "old=&s; let another=old;", &[]);
    check_edit(
        src,
        old,
        35,
        1,
        "read",
        "let another=old;",
        &[("E0502", 34, 33)],
    );
}

#[test]
fn a_copy_at_its_last_use_can_already_be_at_the_destination() {
    let h = histories_in("18/copy_out");
    // Number by declaration. In out the declaration of n precedes
    // the inner pointer, even though n is initialized later.
    for (x, slot, row) in [(&h[1], 2, 9), (&h[6], 1, 37)] {
        assert_eq!(x["events"][4]["direct"], slot);
        assert_eq!(x["events"][5]["target"]["slot"], slot);
        assert_eq!(x["events"][5]["target"]["token"]["first"], row);
        assert_eq!(x["events"][5]["input"], json!({"From":4}));
        assert_eq!(x["shared"]["ends"][0]["after"], 4);
    }
    assert_eq!(h[2]["events"][4]["direct"], Value::Null);
    assert_ne!(h[3]["events"][1]["source"], h[3]["events"][2]["source"]);
    assert_eq!(
        h[4]["shared"]["contents"],
        json!({
            "2":{"root":1,"since":1},"3":{"root":0,"since":0}
        })
    );
    let x = &h[5];
    assert_eq!(x["shared"]["contents"]["4"]["since"], 0);
    assert_eq!(x["shared"]["contents"]["6"]["since"], 5);
    assert_eq!(x["events"][7]["args"], json!([{"From":4},{"From":6}]));
}

#[test]
fn the_boundary_is_a_single_builtin_reference_projection() {
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = folder.path().join("boundary.rs");
    std::fs::write(
        &src,
        r#"
fn get(x:&i32)->i32{ *x }
fn boxed(x:Box<i32>)->i32{ *x }
fn field(x:&(i32,i32))->i32{ (*x).0 }
fn deref(x:&&i32)->i32{ **x }
fn braced(r:&mut i32){let q:&mut i32={r};}
fn again(r:&mut i32){let q:&mut i32=&mut *r; *q=8;}
"#,
    )
    .unwrap();
    let p = output("page", "boundary", &src);
    let f = p["inventory"].as_array().unwrap();
    assert_eq!(f.len(), 6);
    for (row, notice) in f.iter().zip([
        None,
        Some(json!("Outside")),
        Some(json!({"Field":"Number"})),
        Some(json!("Outside")),
        None,
        None,
    ]) {
        assert_eq!(row["drawn"], notice.is_none(), "{row}");
        assert_eq!(row["notice"], json!(notice));
    }
}

#[test]
fn the_heading_distinguishes_the_same_program_with_and_without_copy() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("token.rs");
    let src = r#"fn f(r:&mut Token) {
    edit(r);
}
fn edit(x:&mut Token) {}
#[derive(Clone)]
struct Token(u8);
#[cfg(replicate)]
impl Copy for Token {}
"#;
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    for copy in [true, false] {
        let flags: &[&str] = if copy { &["--cfg", "replicate"] } else { &[] };
        std::fs::write(&file, src).unwrap();
        let p = output_with("page", "token", &file, flags);
        assert_eq!(p["inventory"][0]["drawn"], true);
        let timeline = p["timeline_panel"].as_str().unwrap();
        let tree = roxmltree::Document::parse(timeline).unwrap();
        let header = tree
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("header")
                    && n.attribute("data-rv-label") == Some("r")
            })
            .unwrap();
        let claim = header.attribute("data-tooltip-text").unwrap();
        assert_eq!(
            claim.contains("*r is a Token, so reading it makes a copy."),
            copy,
            "{claim}"
        );
        assert_eq!(
            claim.contains("You can’t move the Token out of *r."),
            !copy,
            "{claim}"
        );
        let edit = src.replace("    edit(r);", "    let z=*r;\n    edit(r);");
        std::fs::write(&file, edit).unwrap();
        let out = Command::new(&rustc)
            .args([
                EDITION,
                "--crate-type=lib",
                "--emit=metadata",
                "--error-format=json",
                "--out-dir",
            ])
            .arg(dir.path())
            .args(flags)
            .arg(&file)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(i32::from(!copy)));
        let mut errors = vec![];
        for line in std::str::from_utf8(&out.stderr).unwrap().lines() {
            let diagnostic: Value = serde_json::from_str(line).unwrap();
            if diagnostic["level"] == "error" && diagnostic["spans"] != json!([]) {
                assert!(diagnostic["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["is_primary"] == true && s["line_start"] == 2));
                errors.push(diagnostic["code"]["code"].clone());
            }
        }
        assert_eq!(errors, if copy { vec![] } else { vec![json!("E0507")] });
    }
}

#[test]
fn a_final_return_uses_its_operand_and_all_of_its_delimiters() {
    let h = histories_in("18/final_return");
    assert_eq!(ops(&h[0]), [("Enter", 3), ("Load", 4), ("Return", 4)]);
    for (i, start, operand) in [(1, 8, 8), (2, 13, 14), (3, 19, 19)] {
        let steps = ops(&h[i]);
        assert_eq!(
            &steps[1..],
            [("Load", operand), ("Compute", operand), ("Store", operand)]
        );
        let [cut] = h[i]["gaps"].as_array().unwrap().as_slice() else {
            panic!("a break after return");
        };
        assert_eq!(cut["first"], start);
        assert_eq!(cut["last"], start);
    }
    assert_eq!(ops(&h[4]), [("Return", 23)]);
    for (i, row) in [(5, 27), (6, 31), (7, 35)] {
        assert_eq!(ops(&h[i]).last(), Some(&("Return", row)));
        assert_eq!(h[i]["gaps"].as_array().unwrap().len(), 1);
    }
    let gaps = h[8]["gaps"].as_array().unwrap();
    assert_eq!(
        gaps.iter()
            .map(|c| c["first"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [39, 40, 41]
    );
}
