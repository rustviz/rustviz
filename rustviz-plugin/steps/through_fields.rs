//! The address of a field and the loan which permits that
//! address need not name the same part of the original owner.
use super::*;

fn history<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    assert!(rows.iter().all(|r| r["decision"] == "Inside"));
    &rows.iter().find(|r| r["name"] == name).unwrap()["values"]["Ok"]
}

#[test]
fn a_child_reborrow_restricts_a_sibling_only_at_the_original_owner() {
    let rows = checked("73/routes");
    let h = history(&rows, "through");
    let src = include_str!("73/routes.rs");
    assert_eq!(
        h["events"][4]["access"],
        json!({"kind":"Mutable","through":true})
    );
    assert_eq!(
        h["shared"]["loans"]["4"],
        json!({"owner":1,"receipt":2,"field":1,"parent":1})
    );
    check_edit(
        src,
        h,
        16,
        0,
        "fields.0.read",
        "let s=&user.name;",
        &[("E0502", 16, 14)],
    );
    check_edit(src, h, 16, 1, "fields.0.read", "let s=&r.name;", &[]);
    check_edit(
        src,
        h,
        16,
        1,
        "fields.0.exclusive",
        "let s=&mut r.name;",
        &[],
    );
    check_edit(
        src,
        h,
        16,
        1,
        "fields.0.assign",
        "r.name=String::new();",
        &[],
    );
    check_edit(
        src,
        h,
        16,
        1,
        "fields.1.read",
        "let s=&r.email;",
        &[("E0502", 16, 15)],
    );
    check_edit(src, h, 18, 0, "fields.1.take", "let s=user.email;", &[]);
    assert_eq!(gap(h, 16)[1]["fields"][0]["take"], false);
    let errors = compiler_errors(&src.replace("println!", "let taken=r.name; println!"));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["code"]["code"], "E0507");

    let lost = &history(&rows, "lost")["shared"]["references"];
    assert_eq!(lost["3"]["lost"], json!({"Replace":9}));
    assert!(lost["6"]["lost"].is_null());
}

#[test]
fn the_path_survives_the_transfer_or_retirement_of_an_intermediate_pointer() {
    let rows = checked("73/routes");
    for (name, call) in [("two_steps", "15"), ("saved", "10")] {
        let s = &history(&rows, name)["shared"];
        assert_eq!(s["targets"]["6"], json!({"root":0,"path":[0,1]}));
        assert_eq!(
            s["writable"][call],
            json!([{"root":0,"path":[0,1],"since":0}])
        );
    }
    let h = history(&rows, "two_steps");
    assert_eq!(
        h["shared"]["contents"]["10"],
        json!({"root":0,"path":[0,0],"since":0})
    );
    assert_eq!(h["shared"]["contents"]["19"], json!({"root":0,"since":15}));
    let rows = checked("73/scores");
    let c = &history(&rows, "change")["shared"]["contents"];
    // Although b was updated more recently, the read of s.left
    // still reaches *a = *b.
    assert_eq!(c["15"], json!({"root":0,"path":[0,0],"since":11}));
    assert_eq!(c["14"], json!({"root":0,"path":[0,1],"since":0}));
}

#[test]
fn a_selected_shared_address_can_have_an_older_wider_origin() {
    let rows = checked("73/inspecting");
    let h = history(&rows, "viewed");
    let s = &h["shared"];
    assert_eq!(h["events"][4]["mode"], "Share");
    assert_eq!(s["loans"].as_object().unwrap().len(), 1);
    assert_eq!(s["references"]["5"]["origin"], json!({"Issue":1}));
    assert_eq!(s["targets"]["2"], json!({"root":0}));
    assert_eq!(s["targets"]["5"], json!({"root":0,"path":[1]}));
    assert_eq!(s["contents"]["7"], json!({"root":0,"path":[1],"since":0}));
    // An older reader of the whole remains an obstacle. One of
    // a disjoint sibling neither waits for nor ends at activation.
    let rows = checked("73/queues");
    let s = &history(&rows, "Inbox::add")["shared"];
    assert_eq!(
        s["at_reservation"]["7"],
        json!([{"issue":4,"by":{"Named":{"slot":2,"receipt":5}}}])
    );
    assert!(s["references"]["2"]["lost"].is_null());
    assert_eq!(s["references"]["5"]["lost"], json!({"Activation":12}));
    let s = &history(&rows, "whole")["shared"];
    assert_eq!(
        s["at_reservation"]["7"],
        json!([{"issue":1,"by":{"Named":{"slot":2,"receipt":5}}}])
    );
    assert_eq!(s["writable"]["12"], json!([{"root":0,"since":0}]));
}

#[test]
fn through_a_method_receiver_a_store_replaces_contents_and_leaves_the_pointer_installed() {
    let rows = checked("73/account");
    let h = history(&rows, "User::rename");
    for (id, op) in [(3, "DropThrough"), (4, "Store")] {
        let action = &h["events"][id];
        assert_eq!(action["op"], op);
        assert_eq!(action["receipt"], 0);
        assert_eq!(action["field"]["index"], 0);
        assert_eq!(
            h["shared"]["contents"][id.to_string()],
            json!({"root":0,"path":[0],"since":0})
        );
    }
    assert_eq!(gap(h, 12)[0]["state"], json!({"Full":0}));
    let visit = history(&rows, "User::visit");
    for (id, op) in [(1, "Load"), (3, "Store")] {
        assert_eq!(visit["events"][id]["op"], op);
        assert_eq!(visit["events"][id]["field"]["index"], 2);
    }
    let p = page::draw("73/account");
    assert!(p["timeline_panel"].as_str().unwrap().contains(
        "The old value of self.name is dropped. Then the value from name moves into self.name."
    ));
}

#[test]
fn one_break_can_name_the_binding_the_pointee_and_a_field() {
    let p = page::draw("73/subjects");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
    let svg = p["timeline_panel"].as_str().unwrap();
    let source = include_str!("73/subjects.rs");
    let line = |fragment: &str| source.lines().position(|s| s.trim() == fragment).unwrap() + 1;
    let mixed = format!("What r points to is borrowed immutably by s. This borrow ends on L{}. r is borrowed immutably by println!. This borrow ends on L{}.", line("let n = s.len();"),line(");"));
    let on_slot = format!("r is borrowed immutably by println!. This borrow ends on L{}. You can read through r, but you can’t write through it or move it here.", line(");"));
    for claim in [
        mixed.as_str(),
        on_slot.as_str(),
        "You can read through r, but you can’t assign to *r here.",
        "len has returned, so this immutable borrow of what r points to ends here, but r is still borrowed.",
        "size has returned, so this immutable borrow of r.name ends here, but r, what r points to, and r.name are still borrowed.",
        "println! has returned, so this immutable borrow of r.name ends here, but what r points to is still borrowed."
    ] {
        assert!(svg.contains(claim), "{claim}");
    }
}

#[test]
fn a_reference_does_not_admit_a_smart_pointer_or_an_arbitrary_method_body() {
    for (file, outside) in [
        (
            "73/field_routes",
            vec![
                ("boxed", json!({"FieldUse":"Through"})),
                ("boxed_star", json!({"FieldUse":"Through"})),
                ("temporary", json!({"FieldUse":"Through"})),
                ("packed", json!({"FieldUse":"Packed"})),
                ("custom", json!({"FieldUse":"Through"})),
                ("explicit_custom", json!({"FieldUse":"Through"})),
            ],
        ),
        (
            "73/receiving",
            vec![
                ("Message::take", json!("Type")),
                ("<Message as Inspect>::see", json!("ImplItem")),
                ("Group::<T>::look", json!("Generic")),
            ],
        ),
    ] {
        let rows = checked(file);
        for r in &rows {
            if let Some((_, why)) = outside.iter().find(|(name, _)| r["name"] == *name) {
                assert_eq!(r["decision"], "Outside");
                assert_eq!(&r["written"]["Err"]["reason"], why);
            } else if file == "73/receiving" {
                assert_eq!(r["decision"], "Inside");
            }
        }
        for (name, _) in outside {
            assert!(rows.iter().any(|r| r["name"] == name));
        }
        assert_eq!(rows.last().unwrap()["decision"], "Inside");
        let p = page::draw(file);
        assert_eq!(
            p["inventory"].as_array().unwrap().last().unwrap()["drawn"],
            true
        );
    }
}

#[test]
fn all_children_of_each_carrier_count_before_reconstructing_demands() {
    // Eleven references to the same eight-field type. Only one
    // selected name, but each loan can restrict every child.
    let src = format!(
        "struct Many {{a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8}}
fn before() {{}}
fn outer(p:&Many) {{
{}
{}
let n=r9.a;
}}
fn after() {{}}",
        (0..10).map(|i| format!("let r{i}=p;")).collect::<String>(),
        "\n".repeat(1_800)
    );
    let rows = membership("many_children", &src);
    assert_eq!(
        ledger(&rows),
        [
            ("before", "Inside"),
            ("outer", "TooLarge"),
            ("after", "Inside")
        ]
    );
    let r = &rows[1];
    assert_eq!(r["dimension"], "ancestry");
    let height = r["lowered"]["Ok"]["size"]["rows"].as_u64().unwrap();
    // Ten statements share a row. Nine intermediate breaks
    // require their own permission answers.
    assert_eq!(r["measured"], 11 * (11 * 8) * (height + 9));
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("many_children.rs");
    std::fs::write(&file, src).unwrap();
    let page = output("page", "many_children", &file);
    let list = &page["inventory"];
    assert_eq!(list[0]["drawn"], true);
    assert_eq!(list[1]["drawn"], false);
    assert_eq!(list[2]["drawn"], true);
}

#[test]
fn receiving_a_pointer_at_a_brace_starts_all_its_columns_there() {
    let rows = checked("73/handing_on");
    let h = history(&rows, "later");
    assert_eq!(h["shared"]["targets"]["6"], json!({"root":0,"path":[0]}));
    assert_eq!(h["events"][4]["row"], 23);
    assert_eq!(h["events"][6]["row"], 24);
    assert_eq!(gap(h, 25)[1]["fields"][0]["exclusive"], true);
    assert_eq!(gap(h, 27)[1]["fields"][0]["exclusive"], false);
    let page = page::draw("73/handing_on");
    let svg = page["timeline_panel"].as_str().unwrap();
    // Preserve the input's identity in the account, but don't
    // send the student through the old binding after a move.
    for wrong in ["r.number ", "r.item ", "r.item.number", "r.number)"] {
        assert!(!svg.contains(wrong), "{wrong}");
    }
    for present in [
        "n is a mutable reference to a u32.",
        "q.number is copied for this calculation.",
        "y is a mutable reference to cart.item.number.",
        "n is an immutable reference to input.item.number.",
    ] {
        assert!(svg.contains(present), "{present}");
    }
}

#[test]
fn a_closing_pointer_does_not_hide_a_loan_of_the_whole_behind_a_field() {
    let rows = checked("73/remaining");
    for (name, at, denial) in [
        ("both", 22, ("E0282", 21, 22)),
        ("together", 34, ("E0381", 34, 33)),
    ] {
        let h = history(&rows, name);
        for (question, edit) in [
            ("through.read", "let _ = &*name;"),
            ("through.write", "let _ = &mut *name;"),
        ] {
            check_edit(
                include_str!("73/remaining.rs"),
                h,
                at,
                1,
                question,
                edit,
                &[denial],
            );
        }
    }
    let p = page::draw("73/remaining");
    let svg = p["timeline_panel"].as_str().unwrap();
    for caption in [
        "q goes out of scope. *q and q.name stay borrowed, because whole and name are still used.",
        "q goes out of scope. q.name and q.email stay borrowed, because name and email are still used.",
        "q goes out of scope. user stays borrowed, because name and email are still used.",
    ] {
        assert!(svg.contains(caption),"{caption}");
    }
}
