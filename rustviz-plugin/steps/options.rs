//! Every unguarded alternative is its own hit, even when it
//! shares the entry, body and every instruction with a sibling.
use super::*;

fn row<'a>(v: &'a [Value], name: &str) -> &'a Value {
    v.iter().find(|r| r["name"] == name).unwrap()
}

fn visits<'a>(v: &'a [Value], name: &str) -> &'a [Value] {
    let f = row(v, name);
    assert_eq!(f["decision"], "Inside", "{name}");
    f["values"]["Ok"].as_array().unwrap()
}

#[test]
fn same_blocks_and_different_outcomes() {
    let rows = checked("142/postage");
    let value = row(&rows, "pair");
    let ways = visits(&rows, "pair");
    assert_eq!(ways.len(), 3);
    assert_eq!(
        value["lowered"]["Ok"]["normal"][0]["value"],
        value["lowered"]["Ok"]["normal"][1]["value"]
    );
    assert_eq!(
        ways[0]["value"]["turns"][0]["fork"]["arms"][0]["options"],
        json!([{"Variant":0},{"Variant":1}])
    );
    for (i, p) in ways.iter().enumerate() {
        let t = &p["value"]["turns"][0];
        assert_eq!(t["arm"], usize::from(i == 2));
        assert_eq!(t["trial"]["member"], json!((i < 2).then_some(i)));
        assert_eq!(t["trial"]["tests"], json!(["Table"]));
    }
    for name in ["outer", "outer_ref", "outer_call", "single", "borrowing"] {
        let paths = visits(&rows, name);
        assert_eq!(paths.len(), 3);
        assert_eq!(paths[0]["value"]["events"], paths[1]["value"]["events"]);
        assert_ne!(paths[0]["value"]["events"], paths[2]["value"]["events"]);
    }
    let rows = checked("142/angles");
    assert_eq!(
        visits(&rows, "tags")[0]["value"]["turns"][0]["fork"]["arms"][0]["options"],
        json!([{"Variant":1},{"Variant":3}])
    );
    for (name, n) in [
        ("extremes", 3),
        ("top", 4),
        ("skip", 5),
        ("fill", 4),
        ("stack", 45),
    ] {
        assert_eq!(visits(&rows, name).len(), n, "{name}");
    }
}

#[test]
fn written_groups_and_test_groups_can_cross() {
    let rows = checked("142/signals");
    let paths = visits(&rows, "alternatives");
    let mut outcomes = Vec::new();
    for p in paths {
        let t = &p["value"]["turns"][0];
        let u = &t["trial"];
        assert_eq!(u["tests"][0], json!({"Keys":[0,1,2,4,5]}));
        outcomes.push(json!([
            t["arm"],
            u["member"],
            &u["tests"].as_array().unwrap()[1..]
        ]));
    }
    assert_eq!(
        Value::Array(outcomes),
        json!([
            [0,null,[]],[1,0,[]],[1,1,[]],[1,2,[{"Low":3},{"High":3}]],
            [2,0,[]],[2,1,[]],[3,null,[{"Low":3}]],[3,null,[{"Low":3},{"High":3}]]
        ])
    );
    assert_eq!(
        visits(&rows, "order")[0]["value"]["turns"][0]["fork"]["arms"][0]["options"],
        json!([
            {"Bits":"6"},{"Bits":"fffffffe"},{"Bits":"ffffffff"}
        ])
    );
    let paths = visits(&rows, "middle");
    for (i, p) in paths.iter().enumerate() {
        let end = &p["value"]["shared"]["ends"][0];
        if i == 2 || i == 3 {
            assert!(end["by"]["Argument"]["call"].is_number());
        } else {
            assert_eq!(end["turn"], 0);
            assert_eq!(end["departed"][0]["uses"][0]["first"], 55);
        }
    }
    let folds = checked("142/folds");
    for (name, n) in [
        ("keys", 7),
        ("upper", 4),
        ("lower", 3),
        ("several", 5),
        ("suffix", 11),
        ("ending", 7),
        ("joined", 7),
        ("later", 15),
    ] {
        assert_eq!(visits(&folds, name).len(), n, "{name}");
    }
}

#[test]
fn each_effective_tag_supplies_its_own_private_payment() {
    let rows = checked("142/outstanding");
    let payments = |name| {
        visits(&rows, name)
            .iter()
            .map(|p| {
                let h = &p["value"];
                let owed = h["parts"]["ladders"]["0"]
                    .as_object()
                    .unwrap()
                    .values()
                    .any(|pay| !pay["Fields"].as_array().unwrap().is_empty());
                assert_eq!(
                    owed,
                    h["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|e| e["op"] == "Drop" && e["value"] == 0)
                );
                if owed {
                    '+'
                } else {
                    '-'
                }
            })
            .collect::<String>()
    };
    assert_eq!(payments("pending"), "--+--");
    assert_eq!(payments("keeping"), "--+--");
    assert_eq!(payments("shared"), "+-+--");
    assert_eq!(payments("remainder"), "---+-");
    assert_eq!(payments("where_to"), "+----");
    // The later written inspection supplies fresh evidence,
    // even after the earlier inspection of this same variable.
    assert_eq!(payments("rerun"), "+--+--+----");
}

#[test]
fn charge_the_members_and_the_full_product_before_evaluation() {
    let rows = checked("142/thresholds");
    for name in ["nine", "wide"] {
        let r = row(&rows, name);
        assert_eq!(r["decision"], "TooLarge");
        assert_eq!(r["written"]["Err"]["reason"]["PatternLimit"], 9);
    }
    for (name, n) in [("expanded", 127), ("extra", 80)] {
        let r = row(&rows, name);
        assert_eq!(r["written"]["Err"]["reason"]["Budget"]["ways"], n);
        assert!(r.get("proof").is_none());
    }
    for name in ["duplicate", "inside", "letters", "hidden", "nested_some"] {
        assert_eq!(row(&rows, name)["decision"], "Outside");
    }
    for (name, n) in [("edge", 8), ("twice", 9), ("four", 64), ("after", 3)] {
        assert_eq!(visits(&rows, name).len(), n);
    }
}
