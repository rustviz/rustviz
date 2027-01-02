use super::*;

#[test]
fn a_construction_belongs_to_an_arm_and_the_one_after_it_belongs_to_all() {
    let functions = checked("46/which_bag");
    for f in &functions {
        assert_eq!(f["decision"], "Inside", "{}", f["name"]);
    }
    for (function, counts) in [
        (1, &[&[8, 17][..], &[12, 17], &[17]][..]),
        (2, &[&[23][..], &[]][..]),
    ] {
        let runs = functions[function]["values"]["Ok"].as_array().unwrap();
        assert_eq!(runs.len(), counts.len());
        for (r, &want) in runs.iter().zip(counts) {
            let events = r["value"]["events"].as_array().unwrap();
            let mut rows = vec![];
            for (i, e) in events
                .iter()
                .enumerate()
                .filter(|(_, e)| e["op"] == "Build")
            {
                assert_eq!(e["shape"]["constructor"], "EmptyVector");
                assert!(e["fields"].as_array().unwrap().is_empty());
                rows.push(e["row"].as_u64().unwrap() as i32);
                assert_eq!(events[i + 1]["op"], "Write");
                assert_eq!(events[i + 1]["input"]["From"], i);
            }
            assert_eq!(rows, want);
        }
    }
}

#[test]
fn the_item_can_be_printed_only_inside_the_other_arm() {
    let src = include_str!("46/one_item.rs");
    let record = checked("46/one_item");
    let h = &record[0]["values"]["Ok"][1]["value"];
    check_edit(src, h, 6, 1, "read", "println!(\"{item}\");", &[]);
    check_edit(
        src,
        h,
        8,
        1,
        "read",
        "println!(\"{item}\");",
        &[("E0382", 8, 4)],
    );
}
