//! Check the order on each way even for two semicolons on the same line.
use super::*;

#[test]
fn ending_an_operand_is_a_consequence_of_this_statement() {
    let check = |r: &Value, first: &[(i32, &str)], other: &[(i32, &str)]| {
        assert_eq!(r["decision"], "Inside", "{}", r["name"]);
        let visits = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(visits.len(), 2);
        for (v, expected) in visits.iter().zip([first, other]) {
            let events = v["value"]["events"].as_array().unwrap();
            let mut got = vec![];
            for (i, e) in events.iter().enumerate() {
                if e["cause"] != "Discard" && e["op"] != "Unused" {
                    continue;
                }
                let value = e["value"].as_u64().unwrap() as usize;
                assert!(value < i);
                got.push((
                    e["row"].as_u64().unwrap() as i32,
                    events[value]["op"].as_str().unwrap(),
                ));
            }
            assert_eq!(got, expected, "{}", r["name"]);
        }
    };
    let short = checked("45/unkept");
    check(
        &short[0],
        &[(3, "Call"), (8, "Call")],
        &[(5, "Call"), (8, "Call")],
    );
    let long = checked("45/the_semicolon");
    check(&long[1], &[(5, "Call")], &[(5, "Call")]);
    check(&long[2], &[(12, "Call"), (15, "Call")], &[(15, "Call")]);
    check(
        &long[3],
        &[(19, "Call"), (19, "Call"), (20, "Call")],
        &[(19, "Call"), (20, "Call")],
    );
    check(&long[4], &[(25, "Read"), (27, "Read")], &[(27, "Read")]);
}
