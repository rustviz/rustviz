//! A loop without a targeting break has no way to the function brace.
use super::*;

#[test]
fn no_final_gap_or_outer_drop() {
    let rows = trace("checked", "87/plain_loop");
    assert_eq!(rows.len(), 13);
    for r in &rows[3..] {
        let name = r["name"].as_str().unwrap();
        assert_eq!(r["decision"], "Inside", "{name}");
        let syntax = &r["written"]["Ok"]["iteration"];
        assert!(syntax["test"].is_null());
        let end = syntax["body"]["last"].as_u64().unwrap();
        let paths = &r["values"]["Ok"];
        let proof = &r["proof"]["Ok"];
        let choice = name == "choose_a_local";
        let edges = if choice {
            json!([[1], [2, 2], [2, 2]])
        } else {
            json!([[1], [2], [2]])
        };
        assert_eq!(paths["exits"], edges, "{name}");
        assert_eq!(proof["exits"], edges, "{name}");
        for (i, (leaf, p)) in paths["words"]
            .as_array()
            .unwrap()
            .iter()
            .zip(proof["words"].as_array().unwrap())
            .enumerate()
        {
            for gap in leaf["value"]["gaps"].as_array().unwrap() {
                assert!(gap["last"].as_u64().unwrap() <= end, "{name}");
            }
            let due = match name {
                "move_after_assigning" if i != 0 => 1,
                "choose_a_local" if i != 0 => leaf["via"][0]["arm"].as_u64().unwrap() as usize,
                _ => 0,
            };
            assert_eq!(
                p["value"]["drops"].as_array().unwrap().len(),
                due,
                "{name} visit {i}"
            );
        }
    }
}

#[test]
fn repeated_use_without_a_repair() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let original = include_str!("../87/cannot_repeat.rs");
    let predictions = [("move_twice", "E0382"), ("write_before_next_read", "E0506")]
        .into_iter()
        .map(|(name, code)| {
            (
                original.find(&format!("fn {name}(")).unwrap(),
                (name.to_string(), Some(code)),
            )
        })
        .collect();
    check_batch(dir.path(), original, &predictions);
}

#[test]
fn edits_in_a_plain_loop() {
    borrows::edits(
        87,
        &[
            ("plain_loop", 10, 175, 107),
            ("other_bodies", 7, 261, 135),
            ("line_breaks", 9, 84, 31),
            ("every_iteration", 12, 510, 290),
            ("a_new_book", 7, 366, 224),
        ],
    )
}

#[test]
fn a_move_is_different_from_a_use() {
    borrows::edits(
        87,
        &[("the_next_use", 10, 688, 425), ("same_line", 5, 273, 179)],
    );
}
