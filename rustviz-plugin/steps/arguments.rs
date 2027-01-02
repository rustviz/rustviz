//! Arguments evaluated left to right, each with one final consumer.
use super::*;

#[test]
fn the_second_test_happens_while_the_first_value_waits() {
    let rows = checked("30/two_arguments");
    let paths = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 4);
    for (index, p) in paths.iter().enumerate() {
        let h = &p["value"];
        let es = h["events"].as_array().unwrap();
        let call = es.iter().position(|e| e["op"] == "Call").unwrap();
        assert_eq!(es[call]["args"].as_array().unwrap().len(), 2);
        for (i, arm) in [index / 2, index % 2].into_iter().enumerate() {
            let t = &h["turns"][i];
            let end = t["end"].as_u64().unwrap() as usize;
            assert_eq!(t["arm"], arm);
            assert_eq!(t["start"], end - 2);
            assert_eq!(es[end - 2]["source"]["slot"], 2 + 2 * i + arm);
            let save = &es[end - 1];
            assert_eq!(save["op"], "Save");
            assert_eq!(save["choice"], t["fork"]["extent"]);
            assert_eq!(save["arm_value"], es[end - 2]["source"]["token"]);
            assert_eq!(save["input"]["From"], end - 2);
            assert_eq!(es[call]["args"][i]["From"], end - 1);
            if i == 0 {
                assert_eq!(es[end]["source"]["slot"], 1)
            } else {
                assert_eq!(end, call)
            }
        }
        for slot in &gap(h, 9).as_array().unwrap()[2..] {
            assert_eq!(slot["read"], false);
        }
    }
}

#[test]
fn local_drops_before_the_call_gets_the_saved_value() {
    let rows = checked("30/argument_then_drop");
    let h = &rows[1]["values"]["Ok"][0]["value"];
    let es = h["events"].as_array().unwrap();
    let i = h["turns"][0]["end"].as_u64().unwrap() as usize;
    assert_eq!(es[i - 2]["op"], "Save");
    assert_eq!(es[i - 2]["row"], 8);
    assert_eq!(es[i - 1]["cause"], json!({"Exit":4}));
    assert_eq!(es[i - 1]["row"], 9);
    assert_eq!(es[i]["op"], "Call");
    assert_eq!(es[i]["args"][0]["From"], i - 2);
    assert_eq!(es[i]["row"], 12);
}

#[test]
fn the_second_input_can_replace_a_name_used_by_the_first() {
    let rows = checked("30/refill_argument");
    let paths = rows[1]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for (arm, path) in paths.iter().enumerate() {
        let h = &path["value"];
        let es = h["events"].as_array().unwrap();
        let old = h["turns"][0]["end"].as_u64().unwrap() as usize - 1;
        let new = es.iter().position(|e| e["op"] == "Write").unwrap();
        let drops = es
            .iter()
            .filter(|e| e["cause"] == json!({"Replace":1}))
            .collect::<Vec<_>>();
        assert_eq!(drops.len(), arm);
        if arm == 1 {
            assert_eq!(drops[0]["value"], 1);
        }
        assert_eq!(es[new + 1]["receipt"], new);
        assert_eq!(es[new + 2]["args"], json!([{"From":old},{"From":new+1}]));
        assert_eq!(gap(h, 8)[1]["read"], false);
        assert_eq!(gap(h, 9)[1]["read"], true);
    }
}

#[test]
fn calls_consume_each_others_results_only_after_their_choices_end() {
    let rows = checked("30/nested_choice_arguments");
    let paths = rows[2]["values"]["Ok"].as_array().unwrap();
    assert_eq!(paths.len(), 3);
    for (index, path) in paths.iter().enumerate() {
        let h = &path["value"];
        let es = h["events"].as_array().unwrap();
        let outer = h["turns"][0]["end"].as_u64().unwrap() as usize;
        assert_eq!(es[outer]["args"][0]["From"], outer - 1);
        assert_eq!(es[outer - 1]["choice"], h["turns"][0]["fork"]["extent"]);
        if index != 2 {
            let inner = h["turns"][1]["end"].as_u64().unwrap() as usize;
            assert_eq!(es[inner]["args"][0]["From"], inner - 1);
            assert_eq!(es[inner - 1]["choice"], h["turns"][1]["fork"]["extent"]);
            assert_eq!(es[outer - 1]["input"]["From"], inner);
        } else {
            assert_eq!(es[outer - 2]["source"]["slot"], 4);
        }
    }
}

#[test]
fn a_calculation_needs_its_argument_boundary_before_a_later_write() {
    let source = r#"#![allow(unused)]
fn pair(a:i32,b:i32){}
fn early(c:bool,mut x:i32){
    pair(if c { x+1 } else { x }, {x=1;x});
}
fn late(c:bool,mut x:i32){
    pair(x+1,if c {x=1; x} else { x });
}
fn added(c:bool,x:i32){
    pair(3+if c {x} else {2},x);
}
fn block(c:bool,x:i32){
    pair({if c {x} else {2}},x);
}
fn after(c:bool,x:i32){pair(3,if c{x}else{2});}
"#;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("calculations.rs");
    std::fs::write(&file, source).unwrap();
    let rows = trace_path("checked", "calculations", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("pair", "Inside"),
            ("early", "Inside"),
            ("late", "Outside"),
            ("added", "Outside"),
            ("block", "Outside"),
            ("after", "Inside")
        ]
    );
    assert_eq!(rows[2]["written"]["Err"]["reason"], "ChangedOperand");
    for i in [1, 5] {
        branches::family(&rows[i]);
    }
    let page = output("page", "calculations", &file);
    for i in [3, 4] {
        assert_eq!(page["inventory"][i]["notice"], "IfArgument");
    }
    for i in [0, 1, 5] {
        assert_eq!(page["inventory"][i]["drawn"], true);
    }
}

#[test]
fn independent_arguments_multiply_ways_but_reuse_the_lanes() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("number_of_choices.rs");
    let source=format!(
        "#![allow(unused)]\nfn add(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8){{}}\nfn six(c:bool){{\n    add(\n{}        7,\n    );\n}}\nfn seven(c:bool){{\n    add(\n{}    );\n}}\nfn after(n:u8){{}}",
        "        if c {1} else {2},\n".repeat(6),
        "        if c {1} else {2},\n".repeat(7));
    std::fs::write(&file, source).unwrap();
    let rows = trace_path("checked", "number_of_choices", &file);
    assert_eq!(
        ledger(&rows),
        [
            ("add", "Inside"),
            ("six", "Inside"),
            ("seven", "TooLarge"),
            ("after", "Inside")
        ]
    );
    branches::family(&rows[1]);
    assert_eq!(rows[1]["values"]["Ok"].as_array().unwrap().len(), 64);
    assert_eq!(rows[2]["dimension"], "ways");
    assert_eq!(rows[2]["measured"], 128);
    let page = output("page", "number_of_choices", &file);
    assert_eq!(page["inventory"][2]["notice"], "TooManyBranches");
    assert_eq!(
        page["notes"][0],
        "Not drawn, because it has too many branches: `seven`."
    );
    for (i, r) in page["inventory"].as_array().unwrap().iter().enumerate() {
        assert_eq!(r["drawn"], i != 2);
    }
}
