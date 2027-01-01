//! Check the history at the written invocation, through the
//! actual allocation-free constructor and on to the final consumer.
use super::*;

fn lists(h: &Value) -> Vec<&Value> {
    h["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["shape"]["constructor"] == "EmptyVector")
        .collect()
}

fn inside(file: &str) -> Vec<Value> {
    let rows = checked(file);
    for r in &rows {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
    }
    rows
}

#[test]
fn the_same_library_line_can_make_two_separate_results() {
    let rows = inside("15/empty_vectors");
    let first = &rows[0]["values"]["Ok"];
    assert_eq!(lists(first).len(), 1);
    assert_eq!(lists(first)[0]["fields"], json!([]));
    assert!(!ops(first).iter().any(|(op, _)| *op == "Call"));
    let ordinary = &rows[1]["values"]["Ok"];
    assert!(lists(ordinary).is_empty() && ops(ordinary).contains(&("Call", 11)));
    for row in &rows[..2] {
        assert_eq!(row["proof"]["Ok"]["drops"].as_array().unwrap().len(), 1);
    }
    let pair = &rows[4]["values"]["Ok"];
    let two = lists(pair);
    assert_eq!(two.len(), 2);
    assert_ne!(two[0]["shape"]["head"], two[1]["shape"]["head"]);
    let src = include_str!("15/empty_vectors.rs");
    for e in two {
        let h = &e["shape"]["head"];
        assert_eq!(
            &src[h["start"].as_u64().unwrap() as usize..h["end"].as_u64().unwrap() as usize],
            "vec!"
        );
    }
    let tuple = &pair["events"][2];
    assert_eq!(tuple["shape"]["constructor"], "Tuple");
    for i in 0..2 {
        assert_eq!(tuple["fields"][i]["element"]["Produced"], i);
    }
    assert!(rows[4]["proof"]["Ok"]["drops"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_eq!(
        ops(&rows[5]["values"]["Ok"]),
        [("Build", 32), ("Call", 32), ("Build", 32), ("Return", 32)]
    );
}

#[test]
fn an_empty_vector_is_a_complete_rhs_before_the_old_drop() {
    let rows = inside("15/empty_vectors");
    let refill = &rows[2]["values"]["Ok"];
    let on_line: Vec<_> = ops(refill).into_iter().filter(|(_, n)| *n == 17).collect();
    assert_eq!(on_line, [("Build", 17), ("Drop", 17), ("Write", 17)]);
    assert_eq!(rows[2]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 2);
    let moved = &rows[3]["values"]["Ok"];
    assert!(!ops(moved).contains(&("Drop", 23)));
    assert_eq!(rows[3]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 1);
    let src = include_str!("15/empty_vectors.rs");
    for (row, denied) in [(17, None), (18, Some(("E0506", 17, 16)))] {
        check_edit(src, refill, row, 1, "read", "old;", denied.as_slice());
    }
    check_edit(src, moved, 23, 0, "assign", "bag = vec![];", &[]);
    check_edit(src, moved, 23, 0, "read", "&bag;", &[("E0382", 23, 22)]);
}

#[test]
fn keep_the_waiting_borrow_and_both_delimiters() {
    let rows = inside("15/empty_arguments");
    let waiting = &rows[1]["values"]["Ok"];
    let src = include_str!("15/empty_arguments.rs");
    check_edit(
        src,
        waiting,
        8,
        0,
        "exclusive",
        "&mut bag;",
        &[("E0502", 8, 6)],
    );
    check_edit(src, waiting, 8, 0, "take", "bag;", &[("E0505", 8, 6)]);
    check_edit(src, waiting, 11, 0, "exclusive", "&mut bag;", &[]);
    check_edit(src, waiting, 11, 0, "take", "bag;", &[]);
    let mixed = &rows[2]["values"]["Ok"];
    assert_eq!(lists(mixed).len(), 1);
    let formats = rows[2]["proof"]["Ok"]["loans"]["formatting"]
        .as_array()
        .unwrap();
    assert_eq!(formats.len(), 1);
    assert_eq!(formats[0]["call"], 3);
    let events = &mixed["events"];
    assert_eq!(events[3]["definition"], "std::format");
    assert_eq!(events[4]["shape"]["constructor"], "EmptyVector");
    assert_eq!(events[6]["operator"], "Ne");
    for (i, origin) in [3, 4, 6].into_iter().enumerate() {
        assert_eq!(events[7]["fields"][i]["element"]["Produced"], origin);
    }
    let tail = &rows[5]["values"]["Ok"];
    assert_eq!(lists(tail)[0]["row"], 28);
    assert_eq!(tail["gaps"].as_array().unwrap().len(), 1);
    assert_eq!(tail["gaps"][0]["first"], 25);
    assert_eq!(tail["gaps"][0]["last"], 25);
}

#[test]
fn resolve_the_macro_even_if_its_name_and_output_match() {
    let rows = checked("15/which_vec");
    assert_eq!(
        ledger(&rows),
        [
            ("alias", "Inside"),
            ("both", "Inside"),
            ("indirect", "Outside"),
            ("namesake", "Outside"),
            ("repeat", "Inside"),
            ("after", "Inside")
        ]
    );
    assert_eq!(lists(&rows[1]["values"]["Ok"]).len(), 2);
    assert!(rows[4]["proof"]["Ok"].is_object());
    for row in &rows[2..4] {
        assert!(row["written"]["Err"].is_object(), "{row}");
        assert!(row["lowered"]["Err"].is_object(), "{row}");
    }
}
