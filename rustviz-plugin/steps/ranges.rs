//! Each ordinal selects one complete chain of instructions.
//! The last comparison alone does not identify it.
use super::*;

fn find<'a>(rows: &'a [Value], name: &str) -> &'a Value {
    rows.iter().find(|r| r["name"] == name).unwrap()
}

fn visits<'a>(rows: &'a [Value], name: &str) -> &'a [Value] {
    find(rows, name)["values"]["Ok"].as_array().unwrap()
}

fn trails(rows: &[Value], name: &str) -> Value {
    Value::Array(
        visits(rows, name)
            .iter()
            .map(|p| {
                let t = &p["value"]["turns"][0];
                json!([t["arm"], t["trial"]["tests"]])
            })
            .collect(),
    )
}

#[test]
fn every_rejection_and_exact_endpoints() {
    let rows = checked("141/ranges");
    let three = json!([
        [0,[{"Low":0},{"High":0}]],
        [1,[{"Low":0}]],
        [1,[{"Low":0},{"High":0}]]
    ]);
    for n in [
        "one",
        "main",
        "let_range",
        "lone",
        "no_name",
        "extrema",
        "maxima",
    ] {
        assert_eq!(trails(&rows, n), three, "{n}");
    }
    assert_eq!(
        trails(&rows, "select"),
        json!([
            [0,[{"Low":0},{"High":0}]],
            [1,[{"Low":0},{"Low":1},{"High":1}]],
            [1,[{"Low":0},{"High":0},{"Low":1},{"High":1}]]
        ])
    );
    let key = |name| {
        visits(&rows, name)[0]["value"]["turns"][0]["fork"]["arms"][0]["label"]["Case"]["selector"]
            .clone()
    };
    assert_eq!(
        key("extrema"),
        json!({"Range":{"low":"80000000000000000000000000000000","high":"0","inclusive":false}})
    );
    assert_eq!(
        key("maxima"),
        json!({"Range":{"low":"1","high":"ffffffffffffffffffffffffffffffff","inclusive":true}})
    );
    assert_eq!(key("point"), json!({"Bits":"3"}));
    assert_eq!(
        trails(&rows, "point")[1],
        json!([1,[{"Keys":[0]},{"Low":1},{"High":1}]])
    );
    assert_eq!(visits(&rows, "transition").len(), 2);
    assert_eq!(visits(&rows, "change").len(), 9);
    assert_eq!(visits(&rows, "earlier").len(), 7);
    assert_eq!(trails(&rows, "earlier")[2], json!([2,[{"Keys":[0,2]}]]));
}

#[test]
fn a_key_group_stops_before_the_first_overlapping_candidate() {
    let rows = checked("141/indexed");
    let tests = trails(&rows, "boundary");
    assert_eq!(tests.as_array().unwrap().len(), 17);
    assert_eq!(
        tests[5],
        json!([3,[{"Low":0},{"Keys":[1]},{"Low":2},{"Keys":[3,4]}]])
    );
    assert_eq!(
        tests[8],
        json!([3,[{"Low":0},{"High":0},{"Keys":[1]},{"Low":2},{"High":2},{"Keys":[3,4]}]])
    );
    assert_eq!(visits(&rows, "direct").len(), 10);
    assert_eq!(visits(&rows, "constructor").len(), 3);
    assert_eq!(visits(&rows, "single").len(), 2);
    assert!(visits(&rows, "single")[0]["value"]["turns"][0]
        .get("trial")
        .is_none());
    assert_eq!(
        find(&rows, "chain")["written"]["Err"]["reason"]["Budget"]["measured"],
        127
    );
}

#[test]
fn through_a_pointer_the_last_inspection_and_last_demand_can_differ() {
    let rows = checked("141/intervals");
    let both = find(&rows, "both");
    let mut edges = std::collections::BTreeSet::new();
    for p in both["proof"]["Ok"].as_array().unwrap() {
        edges.insert(p["value"]["loans"]["ends"][0]["after"].to_string());
    }
    assert_eq!(edges.len(), 2);
    for p in visits(&rows, "both") {
        let h = &p["value"];
        let end = &h["shared"]["ends"][0];
        assert_eq!(end["after"], h["turns"][0]["input"]["From"]);
        assert_eq!(end["by"]["Named"]["slot"], 1);
    }
    let arms = visits(&rows, "later");
    assert_eq!(arms.len(), 7);
    for (i, p) in arms.iter().enumerate() {
        let h = &p["value"];
        let end = &h["shared"]["ends"][0];
        if i == 1 || i == 2 {
            assert_eq!(h["turns"][0]["arm"], 1);
            assert!(end["by"]["Argument"]["call"].is_number());
        } else {
            assert_eq!(end["turn"], 0);
            assert_eq!(end["departed"][0]["uses"][0]["first"], 38);
        }
    }
    for n in ["adjusted", "zero", "product", "test_let", "complete"] {
        assert_eq!(visits(&rows, n).len(), 3, "{n}");
    }
}

#[test]
fn charge_individual_comparisons_and_keep_the_neighbour() {
    let rows = checked("141/edges");
    for (name, n) in [("narrowed", 255), ("six", 81)] {
        let r = find(&rows, name);
        assert_eq!(r["written"]["Err"]["reason"]["Budget"]["ways"], n);
        assert!(r.get("proof").is_none());
    }
    assert_eq!(
        find(&rows, "width")["written"]["Err"]["reason"]["ArmLimit"],
        9
    );
    assert_eq!(find(&rows, "after")["decision"], "Inside");
    assert_eq!(visits(&rows, "predicate").len(), 3);
    assert_eq!(visits(&rows, "prepared").len(), 7);
    assert_eq!(visits(&rows, "hold").len(), 10);
    let h = &visits(&rows, "hold")[0]["value"];
    let links = h["shared"]["ends"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let sites = e["departed"][0]["uses"].as_array().unwrap();
            assert_eq!(sites.len(), 1);
            sites[0]["first"].as_u64().unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(links, [52, 54, 51]);
}
