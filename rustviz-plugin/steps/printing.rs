//! A use through a print can end a loan on a different arm.
use super::*;

#[test]
fn a_print_on_one_arm_keeps_the_loan_through_the_test_on_both() {
    let rows = checked("42/read_aloud");
    let r = &rows[0];
    let src = include_str!("42/read_aloud.rs");
    for i in 0..2 {
        let h = &r["values"]["Ok"][i]["value"];
        let p = &r["proof"]["Ok"][i]["value"]["loans"];
        let calls = p["formatting"].as_array().unwrap();
        assert_eq!(calls.len(), 2 - i);
        for c in calls {
            assert!(c["array"]["index"].is_number());
            let at = c["call"].as_u64().unwrap() as usize;
            let op = &h["events"][at];
            assert!(op["format"].is_object());
            assert_eq!(
                op["row"],
                if c["call"] == calls.last().unwrap()["call"] {
                    8
                } else {
                    4
                }
            );
        }
        let issue = &gap(h, 3)[1]["demands"][0]["issue"];
        assert!(issue.is_number());
        let ends = h["shared"]["ends"].as_array().unwrap();
        let end = ends.iter().find(|e| &e["issue"] == issue).unwrap();
        assert_eq!(gap(h, 3)[1]["exclusive"], false);
        assert_eq!(gap(h, 8)[1]["exclusive"], true);
        if i == 0 {
            assert_eq!(end["by"]["Argument"]["call"], calls[0]["call"]);
            let print = &h["events"][calls[0]["call"].as_u64().unwrap() as usize];
            let capture = &print["args"][0]["From"];
            let address = ends.iter().find(|e| &e["issue"] == capture).unwrap();
            assert_eq!(address["after"], end["after"]);
            for row in [3, 4] {
                check_edit(
                    src,
                    h,
                    row,
                    1,
                    "exclusive",
                    "let _ = &mut title;",
                    &[("E0502", row, 2)],
                );
            }
            check_edit(src, h, 8, 1, "exclusive", "let _ = &mut title;", &[]);
        } else {
            assert_eq!(end["turn"], 0);
            assert_eq!(end["departed"][0]["slot"], 2);
            assert_eq!(end["departed"][0]["uses"][0]["first"], 4);
            check_edit(src, h, 6, 1, "exclusive", "let _ = &mut title;", &[]);
        }
    }
}

#[test]
fn each_way_supplies_its_own_prints_and_receipts() {
    for (file, expected) in [
        ("42/two_letters", &[&[1, 1][..], &[], &[2, 1], &[2, 1]][..]),
        (
            "42/print_twice",
            &[&[2, 1, 1, 0][..], &[1, 0], &[1, 1, 1]][..],
        ),
        ("42/print_a_list", &[&[][..], &[1, 2], &[2, 1], &[1, 0]][..]),
        (
            "42/print_on_arrival",
            &[&[][..], &[1, 1], &[1, 1], &[1]][..],
        ),
    ] {
        let rows = checked(file);
        assert_eq!(rows.len(), expected.len());
        for (r, &counts) in rows.iter().zip(expected) {
            assert_eq!(r["decision"], "Inside", "{} in {file}", r["name"]);
            let one = |h: &Value, p: &Value, n: usize| {
                let events = h["events"].as_array().unwrap();
                let due: Vec<_> = events
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| e.get("format").map(|_| i))
                    .collect();
                let mut found = Vec::new();
                if let Some(ops) = p["loans"].get("formatting") {
                    for op in ops.as_array().unwrap() {
                        let call = op["call"].as_u64().unwrap() as usize;
                        found.push(call);
                        let args = events[call]["args"].as_array().unwrap();
                        assert_eq!(op["array"].is_object(), !args.is_empty());
                    }
                }
                assert_eq!(due.len(), n);
                found.sort_unstable();
                assert_eq!(found, due);
            };
            let h = &r["values"]["Ok"];
            let p = &r["proof"]["Ok"];
            if counts.len() <= 1 {
                one(h, p, counts.first().copied().unwrap_or(0));
            } else {
                assert_eq!(h.as_array().unwrap().len(), counts.len());
                for (i, &n) in counts.iter().enumerate() {
                    one(&h[i]["value"], &p[i]["value"], n);
                }
            }
        }
    }
}
