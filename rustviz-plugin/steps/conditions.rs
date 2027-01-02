//! A refutable let tests a place or scalar value. It installs
//! nothing. The successful edge always comes first.
use super::*;

#[test]
fn the_none_test_does_not_take_the_option() {
    let rows = checked("24/is_none");
    let ways = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(ways.len(), 2);
    for (index, path) in ways.iter().enumerate() {
        let h = &path["value"];
        let turn = &h["turns"][0];
        let arms = &turn["fork"]["arms"];
        assert_eq!(arms[0]["label"]["Let"]["selector"], json!({"Variant":0}));
        assert_eq!(arms[1]["label"], "Skip");
        assert!(arms[1]["body"].is_null());
        assert_eq!(turn["arm"], index);
        let events = h["events"].as_array().unwrap();
        let uses = events
            .iter()
            .filter(|e| e["op"] == "Read" && e["source"]["slot"] == 0)
            .map(|e| (e["mode"].as_str().unwrap(), e["receipt"].as_u64().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(uses, [("Discriminant", 0), ("Move", 0)]);
        assert_eq!(gap(h, 8)[0]["read"], true);
        assert_eq!(gap(h, 8)[0]["take"], false);
        assert_eq!(gap(h, 8)[1]["read"], false);
        assert_eq!(events.iter().any(|e| e["cause"]["Exit"] == 1), index == 1);
    }
}

#[test]
fn both_polarities_and_the_otherwise_edge_keep_their_order() {
    let rows = checked("24/if_bits");
    for (i, n, patterns) in [
        (1, 4, &["ff", "41"][..]),
        (2, 2, &["0"][..]),
        (3, 2, &["1"][..]),
    ] {
        let leaves = rows[i]["values"]["Ok"].as_array().unwrap();
        assert_eq!(leaves.len(), n);
        for (index, path) in leaves.iter().enumerate() {
            let h = &path["value"];
            for (j, bits) in patterns.iter().enumerate() {
                let t = &h["turns"][j];
                let a = &t["fork"]["arms"][0]["label"]["Let"];
                assert_eq!(a["selector"], json!({"Bits":bits}));
                assert!(
                    a["pattern"]["end"].as_u64().unwrap()
                        < t["fork"]["test"]["start"].as_u64().unwrap()
                );
                let bit = (index >> (patterns.len() - 1 - j)) & 1;
                assert_eq!(t["arm"], bit);
                if i == 2 {
                    let used = h["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|e| e["mode"] == "Move");
                    assert_eq!(used, bit == 0);
                }
            }
        }
    }
}

#[test]
fn all_tests_count_even_after_a_test_of_the_same_value() {
    for (file, counts) in [
        ("24/if_chain", &[1, 3, 3][..]),
        ("24/is_none", &[1, 2, 2][..]),
        ("24/if_value", &[2, 2][..]),
        ("24/if_subject", &[1, 2, 2][..]),
        ("24/if_boundaries", &[2, 2, 0, 0, 0, 2][..]),
    ] {
        let rows = checked(file);
        assert_eq!(rows.len(), counts.len());
        for (r, &want) in rows.iter().zip(counts) {
            if want == 0 {
                assert_eq!(r["decision"], "Outside", "{}", r["name"]);
            } else {
                assert_eq!(r["decision"], "Inside", "{}", r["name"]);
                assert_eq!(r["values"]["Ok"].as_array().map_or(1, Vec::len), want);
            }
        }
    }
}

#[test]
fn the_first_leg_of_a_negated_test_is_the_first_block() {
    let records = checked("44/turned_around");
    for (i, slot) in [(1, 1), (2, 2)] {
        let r = &records[i];
        let ways = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(ways.len(), 2);
        for (arm, path) in ways.iter().enumerate() {
            let h = &path["value"];
            let t = &h["turns"][0];
            assert_eq!(t["arm"], arm);
            assert_eq!(t["fork"]["arms"][0]["label"], "Then");
            let input = t["input"]["From"].as_u64().unwrap() as usize;
            let op = &h["events"][input];
            assert_eq!(op["source"]["slot"], 0);
            assert_eq!(op["mode"], "Copy");
            assert_eq!(
                op["source"]["token"]["start"].as_u64().unwrap(),
                t["fork"]["test"]["start"].as_u64().unwrap() + 1
            );
            let moved: Vec<_> = h["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["mode"] == "Move")
                .collect();
            if i == 1 && arm == 0 {
                assert!(moved.is_empty());
            } else {
                assert_eq!(moved.len(), 1);
                let source = if arm == 0 { slot } else { 1 };
                assert_eq!(moved[0]["source"]["slot"], source);
            }
        }
    }
}

#[test]
fn a_boolean_prefix_preserves_the_inner_operations_and_outer_site() {
    let rows = checked("44/which_test");
    let src = include_str!("44/which_test.rs");
    for (row, count, operand) in [
        (1, 2, "From"),
        (2, 2, "Computed"),
        (3, 3, "From"),
        (4, 2, "Constant"),
        (5, 2, "From"),
    ] {
        let ways = rows[row]["values"]["Ok"].as_array().unwrap();
        assert_eq!(ways.len(), count);
        for p in ways {
            let h = &p["value"];
            let t = &h["turns"][0];
            let test = &t["fork"]["test"];
            let bytes = |k: &str| test[k].as_u64().unwrap() as usize;
            let whole = &src[bytes("start")..bytes("end")];
            assert_eq!(
                whole,
                [
                    "",
                    "!present(&ticket)",
                    "(\n        ! /* the test ends on the next line */ (n != 0)\n    )",
                    "!(!(a))",
                    "!false",
                    "!c"
                ][row]
            );
            if operand == "Constant" {
                assert_eq!(t["input"], operand);
            } else {
                assert!(t["input"][operand].is_number());
            }
        }
    }
}

#[test]
fn only_an_immediate_builtin_negation_can_reverse_the_switch() {
    let rows = membership(
        "not_a_test",
        r#"
macro_rules! same { ($e:expr) => { $e } }
struct Flag(bool);
impl std::ops::Not for Flag {
    type Output=bool;
    fn not(self) -> bool { self.0 }
}
fn overload(f: Flag) { if !f {} }
fn part(a: bool, b: bool) { if !a == b {} }
fn via_macro(a: bool) { if !same!(a) {} }
fn result(a: bool) -> bool { !a }
fn different(a: bool, b: bool) { if a != b {} }
fn beside(a: bool) { if /* ! */ !a { println!("!"); } }
"#,
    );
    for (name, want) in [
        ("overload", "Outside"),
        ("part", "Outside"),
        ("via_macro", "Outside"),
        ("result", "Outside"),
        ("different", "Inside"),
        ("beside", "Inside"),
    ] {
        let r = rows.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(r["decision"], want, "{name}");
    }
}
