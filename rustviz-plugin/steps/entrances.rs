//! A single terminator both loads and dispatches. Its set of
//! outgoing losses has two different positions in the account.
use super::*;

#[test]
fn the_load_and_the_departure_can_lose_loans_together() {
    let rows = checked("68/entrances");
    let expected = [
        ("praise", 1, 1),
        ("other_order", 1, 1),
        ("two_players", 1, 2),
        ("only_one", 1, 1),
        ("aside", 2, 1),
    ];
    assert_eq!(rows.len(), expected.len());
    for (r, (name, loads, entries)) in rows.iter().zip(expected) {
        assert_eq!(r["name"], name);
        branches::family(r);
        let paths = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), if name == "aside" { 3 } else { 2 });
        for (arm, path) in paths.iter().enumerate().skip(1) {
            let h = &path["value"];
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends.len(), loads + entries);
            let last = ends[0]["after"].as_u64().unwrap() as usize;
            assert_eq!(h["events"][last]["op"], "Load");
            assert_eq!(h["turns"][0]["start"], last + 1);
            let (read, depart) = ends.split_at(loads);
            for e in read {
                assert_eq!(e["after"], last);
            }
            for e in depart {
                assert_eq!(e["turn"], 0);
                assert!(!e["departed"][0]["uses"].as_array().unwrap().is_empty());
            }
            for group in [read, depart] {
                assert!(group
                    .windows(2)
                    .all(|p| p[0]["issue"].as_u64() < p[1]["issue"].as_u64()));
            }
            let raw = r["proof"]["Ok"][arm]["value"]["loans"]["ends"]
                .as_array()
                .unwrap();
            assert_eq!(raw.len(), ends.len());
            for e in ends {
                assert_eq!(raw.iter().filter(|t| t["issue"] == e["issue"]).count(), 1);
            }
            if name == "praise" || name == "other_order" {
                // The two readings have opposite issue orders.
                // The evidence remains the one actual transition.
                assert_eq!(raw[0]["after"], raw[1]["after"]);
                assert_eq!(raw[0]["before"], raw[1]["before"]);
                assert_ne!(raw[0]["after"], raw[0]["before"]);
                assert!(raw[0]["issue"].as_u64() < raw[1]["issue"].as_u64());
                assert_eq!(raw[0]["issue"] == ends[0]["issue"], name == "other_order");
            }
        }
    }
    let page = page::draw("68/entrances");
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true && r["notice"].is_null()));
}

#[test]
fn the_quiet_arm_releases_the_callers_loans_after_the_test() {
    for (source, name, issues, flag, load, print) in [
        ("68/at_the_switch", "announce", [3, 4], 9, 12, 14),
        ("68/at_the_desk", "check_in", [2, 8], 5, 13, 15),
    ] {
        let rows = checked(source);
        let r = rows.iter().find(|r| r["name"] == name).unwrap();
        branches::family(r);
        let paths = r["values"]["Ok"].as_array().unwrap();
        assert_eq!(paths.len(), 2);
        for (arm, path) in paths.iter().enumerate() {
            let h = &path["value"];
            let ends = h["shared"]["ends"].as_array().unwrap();
            assert_eq!(ends[0]["issue"], flag);
            assert_eq!(ends[0]["after"], load);
            assert_eq!(h["events"][load]["op"], "Load");
            assert_eq!(h["turns"][0]["start"], load + 1);
            for (end, issue) in ends[1..3].iter().zip(issues) {
                assert_eq!(end["issue"], issue);
                if arm == 0 {
                    assert_eq!(end["after"], print);
                    assert_eq!(h["events"][print]["op"], "Complete");
                } else {
                    assert_eq!(end["turn"], 0);
                    assert_eq!(end["departed"][0]["uses"].as_array().unwrap().len(), 1);
                }
            }
            assert_eq!(ends[1]["departed"], ends[2]["departed"]);
        }
    }
}
