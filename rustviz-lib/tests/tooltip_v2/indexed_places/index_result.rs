//! Follow the result of the particular indexing operation through its
//! normal edge. A borrow of a collection alone proves neither a copy
//! for a call nor a write through a returned reference.
use super::{Document, Value, json, render, render_source, replay};

fn timeline(source: &str) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "index_result", source, false);
    let rows = log["records"].as_array().unwrap();
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
    rows.iter()
        .filter(|r| r["panel"] == "timeline")
        .cloned()
        .collect()
}

fn copies(rows: &[Value]) -> Vec<&Value> {
    rows.iter()
        .filter(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["to"]["Call"]["callee"] == "index"
                && r["explain"].as_str().unwrap().contains("Indexing returns")
        })
        .collect()
}

fn writes(rows: &[Value]) -> Vec<&Value> {
    rows.iter()
        .filter(|r| {
            r["fact"]["kind"] == "IndirectWrite"
                && r["explain"]
                    .as_str()
                    .unwrap()
                    .contains("returns a mutable reference to ")
        })
        .collect()
}

fn assert_copy(row: &Value, place: &str, arg: usize, callee: &str) {
    assert_eq!(row["fact"]["loan"]["kind"], "Shared");
    assert_eq!(row["fact"]["loan"]["issue"], row["route"][0]);
    assert_eq!(row["fact"]["to"]["Call"]["at"], row["route"][1]);
    assert_eq!(row["fact"]["to"]["Call"]["argument"], 1);
    for (style, verb) in [("explain", "Rust copies"), ("brief", "Copy of")] {
        let text = row[style].as_str().unwrap();
        assert!(text.ends_with(&format!(
            "Indexing returns an immutable reference. {verb} {place} for argument {arg} of {callee}."
        )), "{text}");
        assert!(text.split_whitespace().count() <= 25, "{text}");
    }
}

fn assert_write(row: &Value, place: &str, owner: &str, replace: bool) {
    assert_eq!(row["fact"]["slot"]["projection"], json!(["deref"]));
    assert_eq!(row["fact"]["anchor"]["name"], owner);
    let (full, short) = if replace {
        assert_eq!(
            row["fact"]["via"]["ReplacedElement"]["drop"],
            row["route"][2]
        );
        (
            format!("Rust drops the old element of {owner} before storing the new one."),
            format!("Drop the old element of {owner} before replacing it."),
        )
    } else {
        assert_eq!(row["fact"]["via"], json!({"Indexed":null}));
        (
            format!("This assignment changes an element of {owner}."),
            format!("Write to an element of {owner}."),
        )
    };
    let explain = row["explain"].as_str().unwrap();
    let brief = row["brief"].as_str().unwrap();
    let (prefix, index, reference) = if explain.starts_with("Indexing ") {
        ("", "Indexing", "Mutable")
    } else {
        (row["label"].as_str().unwrap(), "indexing", "mutable")
    };
    assert_eq!(
        explain,
        format!("{prefix}{index} returns a mutable reference to {place}. {full}")
    );
    assert_eq!(
        brief,
        format!("{prefix}{reference} reference to {place} from indexing. {short}")
    );
    for text in [explain, brief] {
        assert!(text.split_whitespace().count() <= 25, "{text}");
    }
}

#[test]
fn insert_copies_the_referent_before_the_two_phase_call() {
    // bb5[10] returns _11 into bb6, bb6[0] copies (*_11) into
    // _10, bb6[2] passes move _10 after the receiver and position.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "shapes/v13_s05_twophase_vec");
    assert_eq!(
        replay::audit(&Document::parse(&svg).unwrap(), &svg, &rows, &rows),
        Ok(())
    );
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb5[9]", "bb5[10]"]) && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_copy(r, "v[1]", 2, "insert");
    assert_eq!(
        r["explain"],
        "Rust borrows v immutably for v[1]. Indexing returns an immutable reference. Rust copies v[1] for argument 2 of insert."
    );
    assert!(rows.iter().any(|p| p["fact"]["kind"] == "End"
        && p["fact"]["loan"] == r["fact"]["loan"]
        && p["witness"] == "Edge(bb6[0], bb6[1])"));
}

#[test]
fn both_indices_have_their_own_argument_number() {
    // The two copies in bb1 and bb2 become different operands of
    // one insert, even when the selected elements have the same name.
    for (left, right) in [("i", "j"), ("j", "i"), ("i", "i")] {
        let rows = timeline(&format!(
            "fn f(mut v:Vec<usize>,i:usize,j:usize) {{ v.insert(v[{left}], v[{right}]); }}"
        ));
        let found = copies(&rows);
        assert_eq!(found.len(), 2);
        for (at, key, arg) in [("bb0[9]", left, 1), ("bb1[9]", right, 2)] {
            let r = found.iter().find(|p| p["route"][1] == at).unwrap();
            assert_copy(r, &format!("v[{key}]"), arg, "insert");
        }
    }
}

#[test]
fn explicit_receiver_counts_as_an_argument() {
    let rows = timeline(
        "fn give(_:usize,_:usize) {}
        fn f(mut v:Vec<usize>,src:Vec<usize>){
            Vec::insert(&mut v, 0, src[2]);
            give(1,src[0]);
        }",
    );
    let found = copies(&rows);
    assert_eq!(found.len(), 2);
    for (at, key, arg, name) in [("bb0[9]", 2, 3, "insert"), ("bb2[10]", 0, 2, "give")] {
        let r = found.iter().find(|p| p["route"][1] == at).unwrap();
        assert_copy(r, &format!("src[{key}]"), arg, name);
    }
}

#[test]
fn argument_proof_stops_at_a_binding_expression_reborrow_or_join() {
    let rows = timeline(
        "fn f(mut v:Vec<usize>, b:bool) {
        fn read(_: &usize) {}
        let local=v[1];
        v.insert(0,local);
        v.push(v[0]+v[1]);
        read(&v[0]);
        v.push(if b {v[0]} else {v[1]});
        v.push(v[2]);
    }
    fn field(v:Vec<(usize,usize)>,mut w:Vec<usize>){w.push(v[0].0);}",
    );
    let found = copies(&rows);
    assert_eq!(found.len(), 1);
    assert_copy(found[0], "v[2]", 1, "push");
    for style in ["explain", "brief"] {
        assert_eq!(
            rows.iter()
                .filter(|r| r[style].as_str().unwrap().contains("for argument "))
                .count(),
            1
        );
    }
}

#[test]
fn mutable_counter_is_never_read_back_from_the_later_call() {
    let rows = timeline(
        "fn f(mut v: Vec<usize>, mut i:usize){
        v.push(v[i]); i+=1; v.push(v[i]);
    }",
    );
    let found = copies(&rows);
    assert_eq!(found.len(), 2);
    for r in found {
        assert_copy(r, "v[…]", 1, "push");
    }
}

#[test]
fn hashmap_key_passed_by_reference_does_not_name_a_vec_element() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "shapes/v13_s40_two_phase_hashmap");
    assert_eq!(
        replay::audit(&Document::parse(&svg).unwrap(), &svg, &rows, &rows),
        Ok(())
    );
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb4[4]", "bb4[10]"]) && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_copy(r, "the selected value", 2, "insert");
    assert!(
        r["explain"]
            .as_str()
            .unwrap()
            .starts_with("index borrows m immutably.")
    );
}

#[test]
fn only_the_normal_drop_edge_replaces_the_element() {
    // _5 is returned to bb1. drop((*_5)) continues to bb2 for the
    // replacement. The unwind cleanup has a similar store in bb3.
    let rows = timeline("fn f(mut v:Vec<String>,i:usize,s:String){ v[i]=s; }");
    let found = writes(&rows);
    assert_eq!(found.len(), 1);
    let r = found[0];
    assert_eq!(r["route"], json!(["bb0[4]", "bb0[7]", "bb1[2]", "bb2[0]"]));
    assert_eq!(r["witness"], "Point(At(bb2[0]))");
    assert_eq!(r["fact"]["slot"]["local"], 5);
    assert_write(r, "v[i]", "v", true);
}

#[test]
fn replacement_through_a_reference_keeps_the_owner_and_element_distinct() {
    let rows = timeline("fn f(dst:&mut Vec<String>,s:String){ dst[0]=s; }");
    let found = writes(&rows);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0]["route"],
        json!(["bb0[4]", "bb0[5]", "bb1[1]", "bb2[0]"])
    );
    assert_write(found[0], "dst[0]", "*dst", true);
}

#[test]
fn separate_return_slots_in_one_dot_do_not_trade_indices() {
    for (a, b) in [(0, 1), (1, 0), (1, 1)] {
        let rows = timeline(&format!(
            "fn f(mut v:Vec<String>,a:String,b:String){{ v[{a}]=a; v[{b}]=b; }}"
        ));
        let found = writes(&rows);
        assert_eq!(found.len(), 2);
        assert_ne!(found[0]["fact"]["slot"], found[1]["fact"]["slot"]);
        for (store, i) in [("bb2[0]", a), ("bb6[0]", b)] {
            let r = found.iter().find(|p| p["delivery"] == store).unwrap();
            assert_write(r, &format!("v[{i}]"), "v", true);
        }
    }
}

#[test]
fn index_mut_receipts_follow_their_arm_in_both_styles() {
    let rows = timeline(
        "fn f(mut v:Vec<String>,c:bool,s:String){
        if c {v[0]=s;} else {v[1]=s;}
    }",
    );
    let found = writes(&rows);
    assert_eq!(found.len(), 2);
    for (store, place, lead) in [
        ("bb3[0]", "v[0]", "When c is true, "),
        ("bb8[0]", "v[1]", "In the else branch, "),
    ] {
        let r = found.iter().find(|r| r["delivery"] == store).unwrap();
        assert_write(r, place, "v", true);
        for (style, next) in [("explain", "indexing"), ("brief", "mutable")] {
            assert!(
                r[style]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{lead}{next} "))
            );
        }
    }
}

#[test]
fn ordinary_and_checked_writes_do_not_imply_a_drop() {
    let rows = timeline(
        "fn f(mut v:Vec<i32>,i:usize,k:i32) {
        v[i]=k;
        v[i]+=k;
        v[2]=v[1];
    }",
    );
    let found = writes(&rows);
    assert_eq!(found.len(), 3);
    for (store, place) in [("bb1[2]", "v[i]"), ("bb3[0]", "v[i]"), ("bb5[1]", "v[2]")] {
        let r = found.iter().find(|p| p["delivery"] == store).unwrap();
        assert_write(r, place, "v", false);
    }
}

#[test]
fn only_the_element_store_gets_an_index_mut_result() {
    let rows = timeline(
        "fn neighbors(v:&mut Vec<String>,s:String){v[0].clear(); v[1]=s; v[2].push('a');}
    fn field(mut v:Vec<(String,String)>,s:String){v[0].1=s;}
    fn array(v:&mut [i32;4]){v[1]=2;}
    fn explicit(v:&mut Vec<i32>){*std::ops::IndexMut::index_mut(v,0)=2;}
    struct Wrapper(String);
    impl std::ops::Index<usize> for Wrapper {
        type Output=String;
        fn index(&self,_:usize)->&String {&self.0}
    }
    impl std::ops::IndexMut<usize> for Wrapper {
        fn index_mut(&mut self,_:usize)->&mut String {&mut self.0}
    }
    fn custom(mut w:Wrapper,s:String){w[1]=s;}",
    );
    let found = writes(&rows);
    assert_eq!(found.len(), 1);
    assert_write(found[0], "v[1]", "*v", true);
    for (style, word) in [
        ("explain", "returns a mutable reference to "),
        ("brief", "from indexing."),
    ] {
        assert_eq!(
            rows.iter()
                .filter(|r| r[style].as_str().unwrap().contains(word))
                .count(),
            1
        );
    }
}

#[test]
fn rhs_copy_and_lhs_index_mut_are_two_distinct_returns() {
    let rows = timeline("fn f(mut v:Vec<i32>){v[2]=v[1];}");
    let rhs = copies(&rows);
    assert_eq!(rhs.len(), 1);
    let lhs = writes(&rows);
    assert_eq!(lhs.len(), 1);
    assert_write(lhs[0], "v[2]", "v", false);
    assert_ne!(lhs[0]["route"][1], rhs[0]["route"][1]);
    for (style, verb) in [("explain", "Rust copies"), ("brief", "Copy of")] {
        assert!(rhs[0][style].as_str().unwrap().ends_with(&format!(
            "Indexing returns an immutable reference. {verb} v[1] into v[2]."
        )));
    }
}

#[test]
fn checked_add_copies_an_input_instead_of_assigning_it_directly() {
    // _15 = copy (*_16) in bb11. The update in bb13 writes
    // _24.0 after checking _24.1, never _15 itself.
    let rows = timeline(
        "fn f(nums:&mut Vec<i32>){
        for i in 1..nums.len() {
            nums[i]+=nums[i-1];
        }
    }",
    );
    let rhs = copies(&rows);
    assert_eq!(rhs.len(), 1);
    let lhs = writes(&rows);
    assert_eq!(lhs.len(), 1);
    assert_write(lhs[0], "nums[i]", "*nums", false);
    for (style, verb) in [("explain", "Rust copies"), ("brief", "Copy of")] {
        let text = rhs[0][style].as_str().unwrap();
        assert!(text.starts_with("On each pass, "));
        assert!(text.ends_with(&format!("Indexing returns an immutable reference. {verb} the selected value to update nums[i].")),"{text}");
        assert!(text.split_whitespace().count() <= 25);
    }
}

#[test]
fn changed_computed_and_shadowed_keys_do_not_borrow_a_spelling() {
    let rows = timeline(
        "fn f(mut v:Vec<usize>, mut j:usize, i:usize, next:fn()->usize) {
        v[j]=3; j+=1; v[j]=7;
        v[next()]=9;
        { let i=i+1; v.push(v[i]); }
        v.push(v[i]);
    }",
    );
    let stores = writes(&rows);
    assert_eq!(stores.len(), 3);
    for row in stores {
        assert_write(row, "v[…]", "v", false);
    }
    let reads = copies(&rows);
    assert_eq!(reads.len(), 2);
    for row in reads {
        assert_copy(row, "v[…]", 1, "push");
    }
}

#[test]
fn same_subscript_in_different_collections_keeps_its_owner() {
    let rows = timeline(
        "fn f(mut a:Vec<String>,mut b:Vec<String>,s:String,t:String){
        b[0]=s; a[0]=t;
    }",
    );
    let found = writes(&rows);
    assert_eq!(found.len(), 2);
    for (store, owner, local) in [("bb2[0]", "b", 2), ("bb6[0]", "a", 1)] {
        let r = found.iter().find(|p| p["delivery"] == store).unwrap();
        assert_eq!(r["fact"]["anchor"]["id"]["local"], local);
        assert_write(r, &format!("{owner}[0]"), owner, true);
    }
}
