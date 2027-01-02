//! A second selector changes the place. It does not introduce
//! a second operation.
use super::*;

fn inside<'a>(records: &'a [Value], name: &str) -> &'a Value {
    assert!(
        records.iter().all(|r| r["decision"] == "Inside"),
        "{:?}",
        ledger(records)
    );
    &records.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
}

#[test]
fn two_occurrences_of_the_same_definition_have_distinct_paths() {
    let rows = checked("74/district");
    let h = inside(&rows, "distance");
    let a = &h["events"][1]["field"];
    let b = &h["events"][2]["field"];
    assert_eq!(a["definition"], b["definition"]);
    assert_eq!(a["path"], json!([1, 0]));
    assert_eq!(b["path"], json!([0, 0]));
    assert_eq!(h["events"][3]["op"], "Compute");
    let rows = checked("74/atlas");
    let h = inside(&rows, "addresses");
    let paths = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "Borrow" && !e["field"].is_null())
        .map(|e| &e["field"]["path"])
        .collect::<Vec<_>>();
    assert_eq!(json!(paths), json!([[0, 0, 0], [1, 0, 0]]));
    let s = &h["gaps"][1]["slots"][0];
    for i in [0, 1, 2] {
        assert_eq!(s["fields"][i]["read"], false);
    }
    for i in [3, 4, 5, 6, 7, 8, 9] {
        assert_eq!(s["fields"][i]["exclusive"], true);
    }
}

#[test]
fn moving_every_child_leaves_a_different_place_from_moving_the_parent() {
    let src = include_str!("74/refill.rs");
    let rows = checked("74/refill");
    let last = inside(&rows, "last");
    let separate = inside(&rows, "separate");
    let replace = "e.name.first = String::new();";
    check_edit(
        src,
        last,
        21,
        0,
        "fields.1.assign",
        replace,
        &[("E0382", 21, 20)],
    );
    check_edit(src, separate, 32, 0, "fields.1.assign", replace, &[]);
    check_edit(src, last, 21, 0, "fields.0.assign", "e.name = old;", &[]);
    let first = inside(&rows, "first");
    check_edit(
        src,
        first,
        15,
        0,
        "fields.2.take",
        "let t = e.name.last;",
        &[],
    );
    assert_eq!(
        first["parts"]["drops"]["5"],
        json!([{"index":2,"receipt":0}])
    );
    let other = inside(&rows, "other_side");
    assert_eq!(
        other["parts"]["drops"]["12"],
        json!([
            {"index":1,"receipt":7},{"index":2,"receipt":0}
        ])
    );
}

#[test]
fn a_sibling_outlives_a_move_and_a_write_while_a_parent_cannot_be_borrowed() {
    let src = include_str!("74/post.rs");
    let rows = checked("74/post");
    let h = inside(&rows, "visit");
    check_edit(
        src,
        h,
        20,
        0,
        "fields.2.assign",
        "user.address.street = String::new();",
        &[],
    );
    check_edit(
        src,
        h,
        20,
        0,
        "fields.3.read",
        "let q = &user.address.city;",
        &[],
    );
    check_edit(
        src,
        h,
        20,
        0,
        "fields.1.read",
        "let q = &user.address;",
        &[("E0382", 20, 18)],
    );
    check_edit(
        src,
        h,
        22,
        0,
        "fields.1.read",
        "let q = &user.address;",
        &[],
    );
    check_edit(
        src,
        h,
        22,
        0,
        "fields.1.exclusive",
        "let q = &mut user.address;",
        &[("E0502", 22, 19)],
    );
    let finish = inside(&rows, "finish");
    assert_eq!(
        finish["parts"]["drops"]["7"],
        json!([{"index":0,"receipt":0},{"index":3,"receipt":0}])
    );
}

#[test]
fn every_component_has_its_own_source_range() {
    let rows = checked("74/labels");
    let h = inside(&rows, "across");
    let path = &h["events"][1]["field"];
    assert_eq!(path["spelling"], "r#match.café");
    assert_eq!(path["prefix"].as_array().unwrap().len(), 1);
    assert!(
        path["prefix"][0]["first"].as_u64().unwrap() < path["token"]["first"].as_u64().unwrap()
    );
    let draw = page::draw("74/labels");
    let svg = roxmltree::Document::parse(draw["timeline_panel"].as_str().unwrap()).unwrap();
    let arrow = svg
        .descendants()
        .find(|n| {
            n.attribute("data-rv-kind") == Some("arrow")
                && n.attribute("data-tooltip-text")
                    .is_some_and(|s| s.contains("page.r#match.café"))
        })
        .unwrap();
    let details: Value = serde_json::from_str(arrow.attribute("data-rv-details").unwrap()).unwrap();
    let source = include_str!("74/labels.rs");
    let labels = details["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p.as_array().unwrap().len() == 2)
        .unwrap();
    let labels = labels
        .as_array()
        .unwrap()
        .iter()
        .map(|site| {
            let n = |i: usize| site[i].as_u64().unwrap() as usize;
            let line = source.lines().nth(n(0) - 1).unwrap();
            String::from_utf16(&line.encode_utf16().collect::<Vec<_>>()[n(1)..n(2)]).unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(labels, ["r#match", "café"]);
}

#[test]
fn every_excluded_link_keeps_its_own_reason() {
    for r in checked("74/outside_path") {
        let reason = match r["name"].as_str().unwrap() {
            "temporary" => "Temporary",
            "behind" => "Through",
            "packet" => "Packed",
            "block" => "Base",
            "before" | "create" | "after" => {
                assert_eq!(r["decision"], "Inside");
                continue;
            }
            _ => unreachable!(),
        };
        assert_eq!(r["written"]["Err"]["reason"], json!({"FieldUse":reason}));
    }
}

#[test]
fn a_limit_names_the_first_excess_without_following_the_rest_of_the_tree() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("labels.rs");
    let member = "m".repeat(509);
    let code=format!("struct P{{leaf:i32}} struct S{{{member}:P}}\nfn long(p:S){{let t=p.{member}.leaf;}}\nfn longer(ppp:S){{let t=ppp.{member}.leaf;}}\nfn other(p:P){{let t=p.leaf;}}");
    std::fs::write(&path, code).unwrap();
    let result = output("page", "labels", &path);
    let inv = result["inventory"].as_array().unwrap();
    assert_eq!(inv[0]["measured"], 516);
    assert_eq!(inv[1]["measured"], 513);
    assert_eq!(inv[2]["drawn"], true);
}

#[test]
fn a_bounded_family_can_have_more_paths_than_field_definitions() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("tree.rs");
    let mut code = String::from("struct S0 {x:u8}\n");
    for i in 1..=10 {
        let prior = i - 1;
        code.push_str(&format!("struct S{i} {{a:S{prior}, b:S{prior}}}\n"));
    }
    code.push_str("fn large(p:S10) {}\nfn other(p:S0) {let t=p.x;}");
    std::fs::write(&path, code).unwrap();
    let result = output("page", "tree", &path);
    let inv = result["inventory"].as_array().unwrap();
    assert_eq!(inv[0]["notice"], "TooLong");
    let bytes = inv[0]["measured"].as_u64().unwrap();
    assert!((4097..4136).contains(&bytes));
    assert_eq!(inv[0]["limit"], 4096);
    assert_eq!(inv[1]["drawn"], true);
}

// The fixture also contains an implementation item for each
// destructor. The body of the lesson is the free function.
fn owner<'a>(records: &'a [Value], name: &str) -> &'a Value {
    let r = records.iter().find(|r| r["name"] == name).unwrap();
    assert_eq!(r["decision"], "Inside");
    &r["values"]["Ok"]
}

#[test]
fn replacing_a_field_of_an_object_that_has_its_own_destructor() {
    let rows = checked("140/packs");
    let h = owner(&rows, "reply");
    // First the old String, later the entire Inbox. The
    // destructor is called on the Inbox that received the new name.
    assert_eq!(
        h["parts"]["drops"],
        json!({
            "6": [{"index":1,"receipt":0}],
            "13": [{"index":0,"receipt":0}]
        })
    );
    let src = include_str!("140/packs.rs");
    check_edit(src, h, 64, 0, "fields.0.take", "let _x = p.item;", &[]);
    check_edit(
        src,
        h,
        64,
        0,
        "fields.1.assign",
        "p.item.first = String::new();",
        &[],
    );
    check_edit(
        src,
        h,
        64,
        0,
        "fields.1.exclusive",
        "let _x = &mut p.item.first;",
        &[],
    );
    assert_eq!(gap(h, 64)[0]["fields"][1]["take"], false);
    let mut lines: Vec<_> = src.lines().collect();
    lines.insert(63, "let _x = p.item.first;");
    let ds = compiler_errors(&lines.join("\n"));
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0]["code"]["code"], "E0509");
    assert!(ds[0]["spans"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["is_primary"] == true && s["line_start"] == 64));
}

#[test]
fn one_destructor_can_cover_several_fields_or_no_other_drop() {
    let rows = checked("140/seals");
    let file = owner(&rows, "original");
    assert_eq!(file["parts"]["drops"], json!({}));
    assert_eq!(file["events"][10]["cause"], json!({"Exit":0}));
    let handle = owner(&rows, "plain");
    assert_eq!(handle["events"][5]["op"], "WriteField");
    assert_eq!(handle["events"][6]["cause"], json!({"Exit":0}));

    let rows = checked("140/handles");
    let visits = owner(&rows, "both").as_array().unwrap();
    let tables = visits
        .iter()
        .map(|v| &v["value"]["parts"]["ladders"]["0"])
        .collect::<Vec<_>>();
    assert_eq!(
        json!(tables),
        json!([
            {"0":{"Fields":[2]}},
            {"1":{"Fields":[7]}},
            {"2":{"Fields":[]}}
        ])
    );
}

#[test]
fn one_column_can_have_a_whole_and_a_projected_replacement() {
    let rows = checked("140/layers");
    let paths = owner(&rows, "uninit").as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for (i, v) in paths.iter().enumerate() {
        let h = &v["value"];
        let mut costs = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(_, e)| e["op"] == "Drop")
            .map(|(i, e)| (&e["cause"], &h["parts"]["drops"][i.to_string()]));
        if i == 0 {
            assert_eq!(json!(costs.next().unwrap()), json!([{"Replace":0},null]));
        }
        let installed = if i == 0 { 10 } else { 7 };
        assert_eq!(
            json!(costs.collect::<Vec<_>>()),
            json!([
                [{"Field":{"slot":0,"index":1}},[{"index":1,"receipt":installed}]],
                [{"Exit":2},[{"index":0,"receipt":2}]],
                [{"Exit":0},null]
            ])
        );
    }
}
