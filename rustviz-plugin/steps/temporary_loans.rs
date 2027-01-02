//! Destruction and the return of a borrowed argument are distinct.
use super::*;

#[test]
fn temporary_loans_have_a_real_address_and_a_later_end_on_each_selected_way() {
    let rows = checked("81/temporary_string");
    // One number per walk, in the order right, skip. In a test the
    // right side has two continuations. Both see the same loan.
    for (r, expected) in rows[1..]
        .iter()
        .zip([&[1, 0][..], &[2, 0], &[1, 1, 0], &[1, 1]])
    {
        let visits = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(visits.len(), expected.len());
        for (v, &count) in expected.iter().enumerate() {
            let h = &visits[v]["value"];
            let proof = &r["proof"]["Ok"][v]["value"];
            let events = h["events"].as_array().unwrap();
            let mut owners = vec![];
            let mut ends = vec![];
            let mut loans = std::collections::BTreeSet::new();
            for (id, e) in events.iter().enumerate() {
                match e["op"].as_str().unwrap() {
                    "Lend" => {
                        let owner = id - 1;
                        assert_eq!(e["value"], owner);
                        assert_eq!(events[owner]["definition"], "make");
                        owners.push(owner);
                        let loan = &proof["loans"]["issues"][id.to_string()];
                        assert!(proof["loans"]["temporaries"][id.to_string()]["created"].is_array());
                        assert_eq!(h["shared"]["loans"][id.to_string()]["receipt"], owner);
                        assert!(loans.insert(loan["index"].as_u64().unwrap()));
                        assert_eq!(events[id + 1]["op"], "Complete");
                        assert_eq!(events[id + 1]["call"], id + 2);
                        assert_eq!(events[id + 2]["args"], json!([{"From":id}]));
                    }
                    "EndTemporary" => {
                        assert!(actual_drop(e));
                        let owner = e["value"].as_u64().unwrap() as usize;
                        assert!(owner + 3 < id);
                        ends.push(owner);
                        let first = &h["turns"][0];
                        let boundary = if r["name"] == "the_left_side" {
                            "start"
                        } else {
                            "end"
                        };
                        assert!(id < first[boundary].as_u64().unwrap() as usize);
                    }
                    _ => {}
                }
            }
            // The selected block also owns its named title.
            let title = usize::from(r["name"] == "in_a_test" && v != 1);
            assert_eq!(
                events.iter().filter(|e| e["cause"]["Exit"] == 1).count(),
                title
            );
            assert_eq!(proof["drops"].as_array().unwrap().len(), count + title);
            assert_eq!(owners.len(), count);
            assert_eq!(loans.len(), count);
            owners.reverse();
            assert_eq!(ends, owners);
        }
    }
}

#[test]
fn a_temporary_never_becomes_an_editable_name() {
    for sample in ["81/book_title", "81/ticket", "81/which_end"] {
        let rows = checked(sample);
        for r in &rows {
            assert_eq!(r["decision"], "Inside", "{}", r["name"]);
        }
        if sample == "81/book_title" {
            let tail = rows.iter().find(|r| r["name"] == "the_last_line").unwrap();
            for v in tail["values"]["Ok"].as_array().unwrap() {
                let h = &v["value"];
                let events = h["events"].as_array().unwrap();
                let at = events.iter().position(|e| e["op"] == "Write").unwrap();
                let g = h["gaps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|g| g["cut"] == at)
                    .unwrap();
                assert_eq!(g["slots"].as_array().unwrap().len(), 1);
                assert_eq!(events[at - 1]["op"], "EndTemporary");
                assert_eq!(events[at - 2]["op"], "EndTemporary");
            }
        }
    }
}
