//! A field reached through a shared parameter needs its own index
//! and tokens. Callers still reason from lifetimes alone.
use super::*;

fn drawn(name: &str) -> Vec<Value> {
    let rows = checked(name);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    rows
}

#[test]
fn the_getter_reads_the_incoming_reference_and_returns_the_selected_field() {
    for (name, row, slot, index, field, slice) in [
        ("41/named_fields", 0usize, 0, 0, "left", false),
        ("41/named_fields", 1, 0, 1, "right", false),
        ("41/spelled_field", 0, 0, 1, "r#type", false),
        ("41/saved_field", 0, 0, 1, "1", false),
        ("41/field_bound", 0, 0, 0, "n", false),
        ("50/book_name", 0, 0, 0, "name", true),
        ("50/book_name", 1, 0, 1, "author", false),
        ("50/title_slice", 0, 0, 1, "1", true),
        ("50/saved_name", 0, 0, 1, "name", true),
        ("50/choice_name", 0, 0, 0, "name", true),
        ("57/second_title", 0, 1, 0, "name", true),
        ("57/other_title", 0, 1, 0, "name", true),
        ("57/pair_number", 0, 0, 1, "1", false),
        ("57/last_flag", 0, 2, 1, "r#type", false),
    ] {
        let rows = drawn(name);
        let r = &rows[row];
        let h = &r["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        let k = events
            .iter()
            .position(|e| e["mode"]["Field"].is_object())
            .unwrap();
        let read = &events[k];
        assert_eq!(read["op"], "Read");
        assert_eq!(read["source"]["slot"], slot);
        assert_eq!(read["mode"]["Field"]["index"], index);
        assert_eq!(read["mode"]["Field"]["name"], field);
        let ret = events.iter().find(|e| e["op"] == "Return").unwrap();
        assert_eq!(ret["input"], json!({"From":k}));
        let proof = &r["proof"]["Ok"]["loans"];
        assert_eq!(proof["issues"], json!({}));
        assert_eq!(h["shared"]["loans"], json!({}));
        let projections = proof["reborrows"]
            .as_object()
            .unwrap()
            .values()
            .map(one_definition)
            .filter(|e| e.get("field").is_some())
            .collect::<Vec<_>>();
        assert_eq!(projections.len(), 1);
        assert_eq!(projections[0]["source"], slot + 1);
        assert_eq!(projections[0]["field"], index);
        if slice {
            assert_eq!(h["shared"]["slices"], json!([k]));
            let call = &proof["slices"][k.to_string()];
            let output = call["output"].as_u64().unwrap().to_string();
            let conversion = one_definition(&proof["flows"][output]).as_array().unwrap();
            assert_eq!(conversion.len(), 3);
            let input = call["input"].as_u64().unwrap().to_string();
            assert_eq!(
                one_definition(&proof["flows"][input])
                    .as_array()
                    .unwrap()
                    .last(),
                conversion.first()
            );
        } else {
            assert!(proof.get("slices").is_none());
        }
        assert_eq!(
            proof["promise"][0],
            *one_definition(&proof["flows"]["0"])
                .as_array()
                .unwrap()
                .last()
                .unwrap()
        );
    }
}

#[test]
fn a_changed_parameter_supplies_the_field_but_the_signature_still_binds_both_inputs() {
    let rows = drawn("119/changed_pen");
    for (name, current, origin) in [
        ("ink", 3, json!({"Parameter":1})),
        ("Pen::label", 5, json!({"Result":4})),
        ("back", 8, json!({"Parameter":0})),
    ] {
        let r = rows.iter().find(|r| r["name"] == name).unwrap();
        let h = &r["values"]["Ok"];
        let events = h["events"].as_array().unwrap();
        assert_eq!(events[current]["target"]["slot"], 0);
        let field = &events[current + 1];
        assert_eq!(field["mode"]["Field"]["name"], "ink");
        assert_eq!(field["source"]["slot"], 0);
        assert_eq!(field["receipt"], current);
        assert_eq!(
            h["shared"]["references"][current.to_string()]["origin"],
            origin
        );
        assert_eq!(h["shared"]["loans"], json!({}));
    }
    let src = include_str!("119/changed_pen.rs");
    let h = &rows.iter().find(|r| r["name"] == "display").unwrap()["values"]["Ok"];
    for (slot, edit) in [
        (0, "let probe = &mut left;"),
        (1, "let probe = &mut right;"),
    ] {
        check_edit(src, h, 32, slot, "exclusive", edit, &[("E0502", 32, 31)]);
        check_edit(src, h, 33, slot, "exclusive", edit, &[]);
    }
}

#[test]
fn the_second_book_supplies_both_titles_but_only_one_signature_also_requires_the_first() {
    for (example, src, row, positions) in [
        (
            "57/second_title",
            include_str!("57/second_title.rs"),
            13,
            &[1][..],
        ),
        (
            "57/other_title",
            include_str!("57/other_title.rs"),
            15,
            &[0, 1][..],
        ),
    ] {
        let rows = drawn(example);
        let h = &rows[1]["values"]["Ok"];
        let call = h["events"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|e| e["requires"].as_array())
            .unwrap();
        let needed = call
            .iter()
            .map(|e| e["position"].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(needed, positions);

        let conflict = [("E0502", row, row - 1)];
        let first = "let probe = &mut first;";
        let second = "let probe = &mut second;";
        check_edit(
            src,
            h,
            row,
            0,
            "exclusive",
            first,
            if positions.contains(&0) {
                &conflict
            } else {
                &[]
            },
        );
        check_edit(src, h, row, 1, "exclusive", second, &conflict);
        let after_print = if positions.contains(&0) {
            row + 1
        } else {
            row + 2
        };
        if positions.contains(&0) {
            check_edit(src, h, after_print, 0, "exclusive", first, &[]);
        }
        check_edit(src, h, after_print, 1, "exclusive", second, &[]);
    }
}

#[test]
fn the_two_field_calls_borrow_the_whole_receiver_until_their_own_last_uses() {
    let rows = drawn("41/named_fields");
    let h = &rows[2]["values"]["Ok"];
    let src = include_str!("41/named_fields.rs");
    let assign = "p=Pair{left:0,right:1};";
    check_edit(src, h, 15, 0, "assign", assign, &[("E0506", 15, 14)]);
    check_edit(src, h, 17, 0, "assign", assign, &[("E0506", 17, 15)]);
    check_edit(src, h, 18, 0, "assign", assign, &[]);
    check_edit(src, h, 19, 3, "read", "x;", &[("E0505", 18, 14)]);
    check_edit(src, h, 19, 4, "read", "y;", &[("E0505", 18, 15)]);
}

#[test]
fn the_original_owner_remains_required_through_the_return_and_slice() {
    let rows = drawn("41/saved_field");
    let h = &rows[1]["values"]["Ok"];
    let src = include_str!("41/saved_field.rs");
    assert_eq!(h["shared"]["slices"].as_array().unwrap().len(), 1);
    check_edit(src, h, 16, 0, "take", "let probe=t;", &[("E0382", 17, 16)]);
    check_edit(src, h, 16, 3, "read", "z;", &[]);
    check_edit(src, h, 17, 3, "read", "z;", &[("E0505", 16, 12)]);
}

#[test]
fn knowing_the_field_cannot_release_a_second_required_input_early() {
    let rows = drawn("41/field_bound");
    let src = include_str!("41/field_bound.rs");
    let h = &rows[1]["values"]["Ok"];
    let call = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["definition"] == "Key::get")
        .unwrap();
    assert_eq!(call["requires"][0]["position"], 0);
    assert_eq!(call["requires"][1]["position"], 1);
    check_edit(src, h, 13, 1, "assign", "y=1;", &[("E0506", 13, 12)]);
    check_edit(src, h, 14, 1, "assign", "y=1;", &[]);
    check_edit(src, h, 15, 2, "read", "r;", &[("E0506", 14, 12)]);
}
#[test]
fn the_field_can_be_returned_from_a_block_with_two_unrelated_drops() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("exit.rs");
    std::fs::write(
        &path,
        r#"#![allow(unused)]
struct Container { n:u8 }
type Alias=Container;
impl Container{
    fn read<'a>(self:&'a Alias) -> &'a u8 {
        let a=String::new();
        {
            let b=String::new();
            &self /* n */ . r#n
        }
    }
    fn forward(&self)->&u8 {Self::read(self)}
}
"#,
    )
    .unwrap();
    let rows = trace_path("checked", "exit", &path);
    assert_eq!(
        ledger(&rows),
        [
            ("Container::read", "Inside"),
            ("Container::forward", "Inside")
        ]
    );
    let h = &rows[0]["values"]["Ok"];
    let events = h["events"].as_array().unwrap();
    let value = events
        .iter()
        .position(|x| x["mode"]["Field"]["name"] == "r#n")
        .unwrap();
    assert_eq!(events[value]["row"], 9);
    assert_eq!(events[value + 1]["op"], "Return");
    assert_eq!(events[value + 1]["input"], json!({"From":value}));
    let drops = events
        .iter()
        .filter(|x| x["op"] == "Drop")
        .map(|x| x["row"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(drops, [10, 11]);
    let proof = &rows[0]["proof"]["Ok"];
    assert_eq!(proof["drops"].as_array().unwrap().len(), 2);
    assert_eq!(proof["loans"]["issues"], json!({}));
    let page = output("page", "exit", &path);
    for r in page["inventory"].as_array().unwrap() {
        assert_eq!(r["drawn"], true, "{r}");
    }
    let pic = page["timeline_panel"].as_str().unwrap();
    assert!(pic.contains("The caller receives an immutable reference to self.r#n."));
}

#[test]
fn a_field_address_must_be_the_last_value_from_a_shared_parameter() {
    let rows = membership(
        "places",
        r#"
struct Data{ n:u8, s:String }
struct Pair{ first:Data }
impl Data{
    fn direct(&self)->&u8{ &self.n }
    fn saved(&self)->&u8{ let r=&self.n; r }
    fn borrowed_mut(&mut self)->&u8{ &self.n }
    fn slice(&self)->&str{ &self.s }
    fn saved_slice(&self)->&str{ let value: &str = &self.s; value }
    fn other(p:&Self)->&u8{ &p.n }
    fn other_slice(p:&Self)->&str{ &p.s }
}
impl Pair { fn nested(&self)->&u8{ &self.first.n } }
fn free(p:&Data)->&u8 { &p.n }
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("Data::direct", "Inside"),
            ("Data::saved", "Outside"),
            ("Data::borrowed_mut", "Outside"),
            ("Data::slice", "Inside"),
            ("Data::saved_slice", "Outside"),
            ("Data::other", "Inside"),
            ("Data::other_slice", "Inside"),
            ("Pair::nested", "Outside"),
            ("free", "Inside"),
        ]
    );
}
