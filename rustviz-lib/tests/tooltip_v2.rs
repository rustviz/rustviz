//! V2 pins run against the installed binaries, in fresh scratch crates.
//! They run with the variable unset, as users do. Tests of V1 wording opt out.
#[path = "tooltip_v2/dynamic_calls.rs"]
mod dynamic_calls;
#[path = "tooltip_v2/arm_occurrences.rs"]
mod arm_occurrences;
#[path = "tooltip_v2/retained_access.rs"]
mod retained_access;
#[path = "tooltip_v2/staged_geometry.rs"]
mod staged_geometry;
#[path = "tooltip_v2/temporary_receipts.rs"]
mod temporary_receipts;
#[path = "tooltip_v2/shadow_identity.rs"]
mod shadow_identity;
#[path = "tooltip_v2/pattern_declarations.rs"]
mod pattern_declarations;
#[path = "tooltip_v2/same_row_tests.rs"]
mod same_row_tests;
#[path = "tooltip_v2/extern_never.rs"]
mod extern_never;
#[path = "tooltip_v2/constructed_members.rs"]
mod constructed_members;
#[path = "../../rustviz-plugin/src/text_oracle/v2/replay.rs"]
mod replay;
#[path = "tooltip_v2/argument_read.rs"]
mod argument_read;
#[path = "tooltip_v2/book_basics.rs"]
mod book_basics;
#[path = "tooltip_v2/fallback_bounds.rs"]
mod fallback_bounds;
#[path = "tooltip_v2/brief_conditions.rs"]
mod brief_conditions;

#[path = "tooltip_v2/drop_order.rs"]
mod drop_order;
#[path = "tooltip_v2/iterator_holders.rs"]
mod iterator_holders;
#[path = "tooltip_v2/loop_connections.rs"]
mod loop_connections;

#[path = "tooltip_v2/transfer_order.rs"]
mod transfer_order;
#[path = "tooltip_v2/review_fields.rs"]
mod review_fields;
#[path = "tooltip_v2/pointer_arguments.rs"]
mod pointer_arguments;
#[path="tooltip_v2/review_guards.rs"]
mod review_guards;
#[path = "tooltip_v2/review_intervals.rs"]
mod review_intervals;

#[path = "tooltip_v2/indexed_places.rs"]
mod indexed_places;
#[path = "tooltip_v2/intermediate_cut.rs"]
mod intermediate_cut;
#[path = "tooltip_v2/indexed_places/index_result.rs"]
mod index_result;
#[path = "tooltip_v2/paired_literals.rs"]
mod paired_literals;
#[path = "tooltip_v2/temporary_intervals.rs"]
mod temporary_intervals;
#[path = "tooltip_v2/review_paths.rs"]
mod review_paths;
#[path = "tooltip_v2/slot_loans.rs"]
mod slot_loans;
use roxmltree::Document;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path, process::Command};

#[path = "tooltip_v2/guarded_exits.rs"]
mod guarded_exits;
#[path = "tooltip_v2/field_nouns.rs"]
mod field_nouns;
#[path = "tooltip_v2/field_arms.rs"]
mod field_arms;
#[path = "tooltip_v2/mixed_arms.rs"]
mod mixed_arms;
#[path = "tooltip_v2/loop_routes.rs"]
mod loop_routes;
#[path = "tooltip_v2/staged_choices.rs"]
mod staged_choices;
#[path = "tooltip_v2/conditional_scope.rs"]
mod conditional_scope;
#[path = "tooltip_v2/guard_retries.rs"]
mod guard_retries;
#[path = "tooltip_v2/short_guard.rs"]
mod short_guard;

#[path = "tooltip_v2/before_lender.rs"]
mod before_lender;
#[path = "tooltip_v2/source_paint.rs"]
mod source_paint;
#[path = "tooltip_v2/projected_ends.rs"]
mod projected_ends;
#[path = "tooltip_v2/reference_rails.rs"]
mod reference_rails;
#[path = "tooltip_v2/partial_rails.rs"]
mod partial_rails;
#[path = "tooltip_v2/branch_routes.rs"]
mod branch_routes;
#[path = "tooltip_v2/paint_paths.rs"]
mod paint_paths;
#[path = "tooltip_v2/guarded_moves.rs"]
mod guarded_moves;
#[path = "tooltip_v2/iterator_cardinality.rs"]
mod iterator_cardinality;
#[path = "tooltip_v2/reference_payload.rs"]
mod reference_payload;
#[path = "tooltip_v2/contrast.rs"]
mod contrast;
#[path = "tooltip_v2/two_borrows.rs"]
mod two_borrows;
#[path = "tooltip_v2/write_order.rs"]
mod write_order;
#[path = "tooltip_v2/historical_claims.rs"]
mod historical_claims;
#[path = "tooltip_v2/conditional_exits.rs"]
mod conditional_exits;
#[path = "tooltip_v2/scope_conditions.rs"]
mod scope_conditions;
#[path = "tooltip_v2/book_scope.rs"]
mod book_scope;
#[path = "tooltip_v2/visible_values.rs"]
mod visible_values;
#[path = "tooltip_v2/parse_errors.rs"]
mod parse_errors;
#[path = "tooltip_v2/visible_receivers.rs"]
mod visible_receivers;
#[path = "tooltip_v2/borrowed_patterns.rs"]
mod borrowed_patterns;
#[path = "tooltip_v2/long_conditions.rs"]
mod long_conditions;

fn render(dir: &Path, fixture: &str) -> (String, Vec<Value>) {
    let (svg, side) = render_with_census(dir, fixture, false);
    (svg, side["records"].as_array().unwrap().clone())
}
fn render_with_census(dir: &Path, fixture: &str, census: bool) -> (String, Value) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests");
    let book = fixtures.join("book");
    fs::create_dir_all(dir.join("src")).unwrap();
    let filename = format!("{fixture}.rs");
    let path = if book.join(&filename).is_file() {
        book.join(&filename)
    } else {
        fixtures.join(&filename)
    };
    render_source(dir, fixture, &fs::read_to_string(path).unwrap(), census)
}

fn render_source(dir: &Path, fixture: &str, src: &str, census: bool) -> (String, Value) {
    let (panels, side) = render_panels(dir, fixture, src, census);
    (panels["timeline_panel"].as_str().unwrap().into(), side)
}

fn render_panels(dir: &Path, fixture: &str, src: &str, census: bool) -> (Value, Value) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), src).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='example'\nversion='0.1.0'\nedition='2024'\n",
    )
    .unwrap();
    fs::write(
        dir.join("rust-toolchain.toml"),
        include_str!("../../rust-toolchain.toml"),
    )
    .unwrap();
    let log = dir.join("proofs.json");
    if log.exists() {
        fs::remove_file(&log).unwrap();
    }
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin")
        .current_dir(dir)
        .env_remove("RV3_TOOLTIP_V2")
        .env("RV3_TOOLTIP_LOG", &log)
        .env_remove("RV3_FACTS")
        .env_remove("RV3_CONTRACT");
    if census {
        cmd.env("RV3_CONTRACT", "1");
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{fixture} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let panels: Value = serde_json::from_slice(&out.stdout).unwrap();
    let svg = panels["timeline_panel"].as_str().unwrap();
    assert!(
        svg.contains("data-tooltip-brief="),
        "{fixture} has no Brief tooltip"
    );
    // A working pointer target must never be empty in either style.
    // Check the final DOM, independently of the sentence records.
    let svg_doc=Document::parse(svg).unwrap();
    for n in svg_doc.descendants().filter(|n|n.attribute("class").is_some_and(|s|
        s.split_whitespace().any(|v|matches!(v,"tooltip-trigger"|"fn-trigger")))) {
        assert!(n.attribute("class").unwrap().split_whitespace().any(|v|v=="tooltip-trigger"));
        for attr in [replay::TEXT,replay::BRIEF] {
            assert!(n.attribute(attr).is_some_and(|s|!s.trim().is_empty()),
                "{fixture} {:?} pointer target without {attr}",n.attribute("data-rv-id"));
        }
    }
    let side: Value = serde_json::from_slice(&fs::read(log).unwrap()).unwrap();
    if let Some(d)=std::env::var_os("RV3_DUMP_PINS"){
        let dir=std::path::PathBuf::from(d).join(std::thread::current().name().unwrap_or("inline"));
        fs::create_dir_all(&dir).unwrap();
        let target=dir.join(fixture.replace('/',"-"));
        fs::write(target.with_extension("rs"),src).unwrap();
        fs::write(target.with_extension("svg"),svg).unwrap();
        fs::write(target.with_extension("json"),serde_json::to_vec(&side).unwrap()).unwrap();
    }
    assert_eq!(side["errors"], json!([]));
    (panels, side)
}

fn check(fixture: &str, expect: &[(&str, &str, &str)], reject: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    for &(mark, explain, brief) in expect {
        assert!(
            doc.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|s| s.starts_with(mark))
                && n.attribute(replay::TEXT)
                    .is_some_and(|s| s.contains(explain))
                && n.attribute(replay::BRIEF)
                    .is_some_and(|s| s.contains(brief))),
            "{fixture} {mark} missing {explain} / {brief}"
        );
    }
    for text in reject {
        assert!(!svg.match_indices(text).any(|(i,_)| !text.starts_with("mutable ") || !(svg[..i].ends_with("im") || svg[..i].ends_with("Im"))), "{fixture} must not say {text}");
    }
}

#[test]
fn field_move_and_remaining_access() {
    // _3 = move (_1.0: String). Reading p.age compiles, using all
    // of p after this statement gives E0382.
    check(
        "c4_14_partial_move_field",
        &[
            (
                "String::from>p.name@",
                "The value returned by String::from moves to p.name.",
                "Move from String::from’s result to p.name.",
            ),
            ("p.name>n@", "Move from p.name to n.", "Move from p.name to n."),
            ("p@L8-9:line", "p.name was moved out, so you can’t use p as a whole. You can still read p.age.", "p.name moved out. p.age still usable."),
        ],
        &["p moves to n.", "Move p to n."],
    );
}
#[test]
fn different_incoming_edges() {
    // Only the successful downcast moves ((_1 as Some).0: String).
    // The other arm reaches the join with the whole value initialized.
    check(
        "c6_07_if_let_else_string",
        &[
            (
                "name>n@",
                "In the Some arm, move from the String in name to n.",
                "In the Some arm, move from the String in name to n.",
            ),
        ],
        &[
            "\"name moves to n.",
            "On this path, name moves to n.",
            "Move name to n.",
            "On this path, move name to n.",
        ],
    );
}
#[test]
fn distinct_last_reads_and_return_edges() {
    // _2 = &_1 and _3 = &_1. Formatting separately borrows _2 and
    // _3; the two original regions include the _print terminator.
    check(
        "c4_06_nll_shared_then_mut",
        &[
            (
                "r1@L5:dot",
                "last direct use of the reference in r1",
                "Last direct use of r1.",
            ),
            (
                "r2@L5:dot",
                "last direct use of the reference in r2",
                "Last direct use of r2.",
            ),
            (
                "s@L5:dot",
                "created for r1 ends when the call in println! returns",
                "The immutable borrow of s created for r2 ends on return in println!.",
            ),
            (
                "s>r3@",
                "r3 receives a mutable reference to s (requires mut on s).",
                "s borrowed for r3 (mutable, requires mut on s).",
            ),
            (
                "r3@L7:dot",
                "push_str borrows *r3 mutably until the call returns.",
                "Mutable borrow of *r3 for push_str until return.",
            ),
        ],
        &[
            "r1 receives a mutable reference",
            "r2 receives a mutable reference",
        ],
    );
}
#[test]
fn ties_are_not_referent_predictions() {
    // fn longest<'a>(&'a str, &'a str) -> &'a str. Neither formal
    // uniquely determines the returned reference.
    check(
        "c10_07_longest_inner_scope",
        &[
            (
                "result@L9:dot",
                "both parameters (from string1 and string2) share a lifetime",
                "both inputs (from string1 and string2) to its result",
            ),
            (
                "result@L9:dot",
                "keeps string1 and string2 borrowed through the last direct use of result",
                "string1 and string2 stay borrowed through result’s last direct use.",
            ),
        ],
        &["result refers to string1", "result refers to string2"],
    );
}
#[test]
fn scratch_move_does_not_change_source_mode() {
    // _3 = copy _1 followed by add_one(move _3).
    check(
        "c4_15_mutate_copy_int",
        &[(
            "a>add_one@",
            "Copy from a to x in add_one.",
            "Copy from a to x in add_one.",
        )],
        &["a moves to parameter", "Move a to parameter"],
    );
}
#[test]
fn staged_noncopy_argument() {
    // _3 = move _1 followed by takes(move _3).
    check(
        "c4_12_move_then_reassign",
        &[(
            "s@b4_p1>takes@",
            "Move from s to s in takes.",
            "Move from s to s in takes.",
        )],
        &["Copy s to parameter"],
    );
}
#[test]
fn closure_aggregate_is_not_an_invocation() {
    // _2 = {closure...} { s: move _1 }; _4 = move _2; call_once(move _4, ...).
    check(
        "c13_02_fnonce_move_return",
        &[
            (
                "f>f@",
                "Move from f to the closure call.",
                "Move from f to the closure call.",
            ),
            (
                "f>t@",
                "t receives the value returned by f.",
                "t gets f’s result.",
            ),
            (
                "s>f@",
                "Move from s to the closure in f.",
                "Move from s to the closure in f.",
            ),
        ],
        &["s moves to parameter 1 of call_once"],
    );
}
#[test]
fn write_is_to_the_projected_place() {
    // (*_1).0 = const 0_u32, _1: &mut Counter
    check(
        "x02_mut_self_field_assign_plain",
        &[(
            "self.n@L7:dot",
            "This assignment writes a new value to self.n.",
            "self.n is written here.",
        )],
        &["Write to self.", "Write to *self."],
    );
}

#[test]
fn shared_reference_in_a_mutable_slot() {
    // *mut_of_shared = &b. This changes the stored reference and
    // gives no write permission to the underlying String.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "fubatch1_rt38_shared_of_mut_vs_mut_of_shared");
    let writes: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "WriteThrough")
        .collect();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0]["fact"]["dest"]["ty"], "SharedRef");
    assert!(svg.contains("writes a new immutable reference to *mut_of_shared."));
    assert!(!svg.contains("a mutable reference to *mut_of_shared"));
}

#[test]
fn signature_for_library_receiver_and_lifetime_parameterized_result() {
    // String::as_str(&self) -> &str, followed by _2 = &(*_3).
    check(
        "c8_16_as_str",
        &[
            (
                "as_str>t@",
                "t gets an immutable reference by reborrowing as_str’s result.",
                "t gets a reborrow of as_str’s result.",
            ),
            (
                "t@L3:dot",
                "the receiver (from s) shares a lifetime",
                "as_str ties the receiver (from s)",
            ),
        ],
        &["t now holds a mutable reference"],
    );
    // mk(&mut String) -> H<'_>. The lifetime argument belongs to
    // the returned struct. downgrade(&mut String) -> &str is shared.
    check(
        "shared_ref_holding_mut_loan_1122",
        &[
            (
                "hf@L55:dot",
                "In mk’s signature, s (from f) shares a lifetime",
                "s (from f)",
            ),
            (
                "ra@L15:dot",
                "ra now holds an immutable reference.",
                "ra gets an immutable reference.",
            ),
        ],
        &["ra now holds a mutable reference"],
    );
}

#[test]
fn copied_holder_last_use_does_not_release_the_loan() {
    // _3 = copy _2 and a later branch reads _3. _2 is dead after
    // the copy, but the region borrowed from _1 extends into that arm.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "copied_ref_end_in_arm_then_fn_1532");
    let copy = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Copy" && r["fact"]["source"]["name"] == "a")
        .unwrap();
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "LastUse"
        && r["fact"]["holder"]["name"] == "a"
        && r["witness"] == copy["witness"]));
    assert!(!rows
        .iter()
        .any(|r| r["fact"]["kind"] == "End" && r["mark"].as_str().unwrap().contains("@L4:")));
}

#[test]
fn outlives_is_not_equality() {
    // shorten<'a,'b>(x:&'a str,_y:&'b str)->&'b str where 'a:'b.
    // In pick the equality is instead with the first argument.
    check(
        "outlives_bound_1125",
        &[
            (
                "r1@L8:dot",
                "_y (from t1) shares a lifetime",
                "shorten ties _y",
            ),
            (
                "r2@L13:dot",
                "x (from s2) shares a lifetime",
                "pick ties x",
            ),
            (
                "p4@L25:dot",
                "_y (from t4) shares a lifetime",
                "part ties _y",
            ),
        ],
        &[
            "shorten ties x",
            "pick ties y",
            "part ties x",
        ],
    );
}

#[test]
fn shared_reborrow_and_constant_index() {
    // _7 = copy _3[0 of 2], _10 = &(*_7), _9 = read(move _10).
    check(
        "aggregate_hold_end_1941",
        &[
            (
                "items@b4_p0>first@",
                "Copy from the immutable reference in items[0] to first.",
                "Copy from items[0] to first.",
            ),
            (
                "first@L10:call",
                "read reborrows *first immutably.",
                "Immutable reborrow of *first for read.",
            ),
        ],
        &["items[1] is copied to first.", "mutable borrow of *first"],
    );
}

#[test]
fn flagged_and_unconditional_drops() {
    // In ElaborateDrops, switchInt(copy _18) gates drop(_1), and
    // switchInt(copy _17) gates drop(_5).
    check(
        "collection_drop_holds_flag",
        &[
            (
                "words@L12:dot",
                "checks a drop flag and drops words",
                "words dropped if initialized.",
            ),
            (
                "maybe@L12:dot",
                "checks a drop flag and drops maybe",
                "maybe dropped if initialized.",
            ),
        ],
        &[
            "Rust drops the value in words here.",
            "Rust drops the value in maybe here.",
        ],
    );
    // Closure in the same body. ElaborateDrops leaves drop(_1).
    check(
        "alias_d_capture",
        &[("s2@L17:dot", "s2 goes out of scope. Its resource is dropped.", "s2 goes out of scope. Resource dropped.")],
        &["Drop s2 if initialized."],
    );
}

#[test]
fn transfer_across_replacement_drop() {
    // bb5 assigns _14 = move _8 before drop(_4). Normal successor
    // bb7 assigns _4 = move _14. The guard failure cannot reach bb5.
    check(
        "arm_join_boundaries_1966",
        &[(
            "binding>saved@",
            "When matching Some and flag is true, move from binding to saved.",
            "When matching Some and flag is true, move from binding to saved.",
        )],
        &["Copy binding to saved."],
    );
}

#[test]
fn iterator_payload_is_distinct_from_iterator() {
    // Iterator::next writes _11. The Some edge goes to bb14, where
    // _16 = move ((_11 as Some).0: String). _8 is still dropped.
    check(
        "c8_15_vec_for_by_value",
        &[
            (
                "(temporary)>s@",
                "On each pass, move from the iterator item to s.",
                "On each pass, move from the iterator item to s.",
            ),
            (
                "(temporary)@L5:dot",
                "Rust drops this iterator here.",
                "After the loop, this iterator dropped.",
            ),
        ],
        &["iter moves to s.", "iter now holds", "Drop iter."],
    );
}

#[test]
fn for_loop_exit_is_not_the_imaginary_edge() {
    // '?2 contains bb9[0] and bb10, but not the real exit bb11[0].
    // The FalseEdge into the loop body is imaginary in both functions.
    check(
        "c8_04_vec_for_ref",
        &[(
            "v@L5:dot",
            "After the loop, the immutable borrow of v ends here.",
            "After the loop, the immutable borrow of v ends.",
        )],
        &["mutable borrow of v"],
    );
    check(
        "c8_05_vec_for_mut",
        &[
            (
                "v@L5:dot",
                "the mutable borrow of v ends here.",
                "the mutable borrow of v ends.",
            ),
            ("i@L4:dot", "writes a new value to *i.", "*i is written here."),
        ],
        &["write to i."],
    );
}

#[test]
fn anonymous_product_parameter() {
    // first: _2 = move (_1.0), peek: _2 = &((*_1).0).
    check(
        "param_patterns",
        &[
            (
                "a@L3:dot",
                "The caller passes a value as argument 1. Move the first field of argument 1 into a.",
                "Move the first field of argument 1 into a.",
            ),
            (
                "s@L7:dot",
                "The caller passes an immutable reference as argument 1. s receives an immutable reference to field 0 behind argument 1.",
                "s receives an immutable reference to field 0 behind argument 1.",
            ),
            (
                "name@L15:dot",
                "Move field name of argument 1 into name.",
                "Move field name of argument 1 into name.",
            ),
        ],
        &["Move the second field of argument 1 into a","a receives the second field", "s receives a mutable reference"],
    );
}

#[test]
fn try_success_and_let_else() {
    // Try::branch(move _4), _10 = copy ((_3 as Continue).0), _2 = copy _10.
    check(
        "c9_07_question_result_string",
        &[(
            "parse>n@",
            "When ? succeeds, copy from the success value from ? to n.",
            "When ? succeeds, copy from the success value from ? to n.",
        )],
        &["val is copied to n.", "residual from ? is copied to n."],
    );
    check(
        "c6_08_let_else",
        &[(
            "s>x@",
            "move from the String in s to x.",
            "move from the String in s to x.",
        )],
        &["On this path, s moves to x."],
    );
}

#[test]
fn captures_retain_their_mode() {
    // _7 = {closure} { list: move _1 } then spawn(move _7).
    check(
        "c13_04_thread_spawn_move",
        &[(
            "list>thread::spawn@",
            "Move from list to the closure passed to spawn, which requires a 'static closure.",
            "Move from list to the closure passed to spawn, which requires a 'static closure.",
        )],
        &["list moves to parameter 1 of spawn."],
    );
    // _5 = &_1 then _4 = {closure} { list: move _5 }.
    check(
        "c13_12_closure_borrow_then_use",
        &[(
            "list>only_borrows@",
            "captures an immutable reference to list.",
            "only_borrows captures an immutable reference to list.",
        )],
        &[
            "list moves to the closure",
            "An immutable borrow of list starts here. An immutable borrow of list starts here.",
        ],
    );
}

#[test]
fn source_only_when_destination_is_anonymous() {
    // inferred_element: _5 = move _2. The scratch tuple is unnamed.
    check(
        "aggregate_reborrow_1657",
        &[(
            "original@L33:dot",
            "original’s value has moved. You can’t use original.",
            "original moved. Unusable.",
        )],
        &["copies the mutable reference out of original."],
    );
}

// A one-letter binding must be changed as a whole word, never
// inside a verb. This is test stimulus selection only.
fn participant_range(text: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(name).find_map(|(i, _)| {
        let end = i + name.len();
        (!text[..i].chars().next_back().is_some_and(ident)
            && !text[end..].chars().next().is_some_and(ident))
        .then_some(i..end)
    })
}

#[test]
fn attachment_mutations_every_kind() {
    let mut done = BTreeSet::new();
    for fixture in [
        "c4_06_nll_shared_then_mut",
        "c4_14_partial_move_field",
        "m_07_tuple_var_destructure_move",
        "c6_07_if_let_else_string",
        "reassign_branch_value_1010",
        "c4_15_mutate_copy_int",
        "c10_07_longest_inner_scope",
        "x02_mut_self_field_assign_plain",
        "c8_05_vec_for_mut",
        "c5_03_build_user_shorthand",
        "c13_06_iter_map_collect",
        "c13_01_closure_param",
        "x09_static_item",
        "aggregate_hold_end_1941",
        "reborrow_outlives_repoint_1182",
        "vfix14c_nc14_expr_tree_eval",
        "m_17_borrow_mut_then_read",
        "c6_08_let_else",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (authority, approved) = render(dir.path(), fixture);
        let (xml, submitted) = render(dir.path(), fixture);
        let before = Document::parse(&authority).unwrap();
        let doc = Document::parse(&xml).unwrap();
        let validate = |s: &str, rows: &[Value]| replay::audit(&before, s, &approved, rows);
        if approved != submitted {
            for (a, b) in approved.iter().zip(&submitted) {
                if a == b {
                    continue;
                }
                for key in a.as_object().unwrap().keys() {
                    assert_eq!(a[key], b[key], "{fixture} proof {} {key}", a["id"])
                }
                break;
            }
        }
        validate(&xml, &submitted).unwrap();
        for (i, r) in submitted.iter().enumerate() {
            let kind = r["fact"]["kind"].as_str().unwrap();
            // In a joint phrase the holder lives in the preceding
            // range. Forge the second range independently, then test
            // all five mutations on a standalone direct use below.
            if r["phrase"]=="BothPaths"{
                let first=submitted[..i].iter().rev().find(|q|q["node"]==r["node"]).unwrap();
                assert_eq!(first["phrase"],"LastDirect");
                assert_eq!(first["fact"]["holder"],r["fact"]["holder"]);
                let mut forged=submitted.clone();
                forged[i]["fact"]["holder"]["name"]="other_place".into();
                assert!(validate(&xml,&forged).is_err());
                continue
            }
            if !done.insert(kind.to_string()) {
                continue;
            }
            let node = doc
                .descendants()
                .filter(|n| n.is_element())
                .nth(r["node"].as_u64().unwrap() as usize)
                .unwrap();
            // Use the selected proof's range even on a multi-fact mark.
            // Fixtures contain no XML-sensitive identifiers.
            let change = |attr: &str, span: &str, replacement: String| {
                let start = r[span][0].as_u64().unwrap() as usize;
                let end = r[span][1].as_u64().unwrap() as usize;
                let mut text = node.attribute(attr).unwrap().to_owned();
                assert_ne!(&text[start..end], replacement);
                text.replace_range(start..end, &replacement);
                let mut m = xml.clone();
                m.replace_range(
                    node.attribute_node(attr).unwrap().range_value(),
                    &replay::escape(&text),
                );
                assert!(Document::parse(&m).is_ok());
                assert!(validate(&m, &submitted).is_err(), "{kind} accepted {attr}");
            };
            let fact = &r["fact"];
            let brief = r["brief"].as_str().unwrap();
            let explain = r["explain"].as_str().unwrap();
            let participant = [
                "/source/name",
                "/label/Frame/argument_of",
                "/label/Header/name",
                "/label/Column/place/name",
                "/label/Arm/name",
                "/label/Function/name",
                "/method/method",
                "/mode/Reborrow/source/name",
                "/receiver",
                "/delivery/origin/Borrow/source/name",
                "/delivery/origin/Binding/place/name",
                "/delivery/destination/Binding/dest/name",
                "/loan/source/name",
                "/certificate/via/name",
                "/subject/name",
                "/holder/name",
                "/dest/name",
                "/anchor/name",
                "/via/Item/name",
                "/target/name",
                "/place/name",
                "/passed/callee",
                "/callee",
            ]
            .iter()
            .find_map(|p| {
                fact.pointer(p)?
                    .as_str()
                    .filter(|n| participant_range(brief, n).is_some())
            })
            .or_else(|| (fact["label"].get("Frame").is_some()).then_some("closure"))
            .unwrap_or_else(||panic!("missing participant for {kind} {brief} {fact}"));
            let wrong = participant_range(brief, participant).unwrap();
            let mut forged = brief.to_owned();
            forged.replace_range(wrong, "other_place");
            change(replay::BRIEF, "brief_range", forged);
            eprintln!("V2_MUTATION {kind} participant killed");
            let qualifier = if !r["scope_anchor"].is_null() {
                format!("In the opposite arm, {brief}")
            } else if let Some(prefix) = r["label"].as_str() {
                brief.strip_prefix(prefix).unwrap().into()
            } else {
                format!("On the other path, {brief}")
            };
            change(replay::BRIEF, "brief_range", qualifier);
            eprintln!("V2_MUTATION {kind} qualifier killed");
            let target = [
                "/to/Place/name",
                "/delivery/destination/Binding/dest/name",
                "/to/Call/callee",
                "/receiver",
                "/loan/receiver/name",
                "/dest/name",
            ]
            .iter()
            .find_map(|p| {
                fact.pointer(p)?
                    .as_str()
                    .filter(|n| participant_range(explain, n).is_some())
            })
            .or_else(|| {
                r["input"]["name"].as_str().filter(|n|participant_range(explain,n).is_some())
            })
            .or_else(|| {
                explain
                    .contains("the return value")
                    .then_some("the return value")
            });
            let dest = match target {
                Some(t) => {
                    let mut text = explain.to_owned();
                    text.replace_range(participant_range(explain, t).unwrap(), "other_destination");
                    text
                }
                // A state, last use or join has no destination slot.
                // Add a directed transfer that this proof doesn't grant.
                None => format!("{explain} Move {participant} to other_destination."),
            };
            change(replay::TEXT, "range", dest);
            eprintln!("V2_MUTATION {kind} destination killed");
            let alternative = match kind {
                "Move" => explain.replace("Move from ", "Copy from ").replace("move from ", "copy from "),
                "Copy" => explain.replace("Copy from ", "Move from ").replace("copy from ", "move from ").replace(" copies ", " moves "),
                "Borrow" | "End" if explain.contains("immutable") => {
                    explain.replace("immutable", "mutable")
                }
                "Reserve" if explain.contains(" borrows ") => explain.replace(" borrows "," moves "),
                "Activate" if explain.contains("mutably")=>explain.replace("mutably","immutably"),
                "End" if r["phrase"]=="Finish"=>"even after the call returns.".into(),
                "Reserve" | "Activate" | "End" | "Borrow" => explain.replace("mutable", "immutable"),
                "Drop" | "StorageEnd" => format!("An immutable borrow of {participant} starts here."),
                _ => format!("Rust drops the value in {participant} here."),
            };
            change(replay::TEXT, "range", alternative);
            eprintln!("V2_MUTATION {kind} kind killed");
            // Swap both styles and proof lists with a different mark,
            // leaving the surrounding drawing, identities and DOM intact.
            let other = doc
                .descendants()
                .find(|n| {
                    n.has_attribute(replay::IDS)
                        && n.attribute("data-rv-id") != node.attribute("data-rv-id")
                })
                .unwrap();
            let mut edits = vec![];
            for a in [replay::TEXT, replay::BRIEF, replay::IDS] {
                let left = node.attribute_node(a).unwrap().range_value();
                let right = other.attribute_node(a).unwrap().range_value();
                edits.push((left.clone(), &xml[right.clone()]));
                edits.push((right, &xml[left]));
            }
            edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
            let mut swapped = xml.clone();
            for (range, value) in edits {
                swapped.replace_range(range, value)
            }
            assert!(Document::parse(&swapped).is_ok());
            assert!(validate(&swapped, &submitted).is_err());
            eprintln!("V2_MUTATION {kind} attachment killed");
            let mut ids = xml.clone();
            ids.replace_range(
                node.attribute_node(replay::IDS).unwrap().range_value(),
                "999:0-1:0-1",
            );
            assert!(validate(&ids, &submitted).is_err());
            // Also reject a tampered typed submission with intact SVG.
            for field in ["kind", "to", "source", "loan"] {
                let mut altered = submitted.clone();
                altered[i]["fact"][field] = json!("wrong");
                assert!(validate(&xml, &altered).is_err());
            }
        }
    }
    let expected = BTreeSet::from(
        [
            "Move",
            "Copy",
            "Handoff",
            "Borrow",
            "Consumed",
            "Reserve",
            "Activate",
            "End",
            "Duration",
            "NoPayload",
            "RegionEnd",
            "CopyBehavior",
            "ReferenceType",
            "Store",
            "Parameter",
            "Result",
            "Relay",
            "Yielded",
            "Constant",
            "WriteThrough",
            "PartTaken",
            "DirectLimit",
            "ReferentWrite",
            "IndirectWrite",
            "Signature",
            "HeldThrough",
            "LastUse",
            "CallerBoundary",
            "StorageEnd",
            "Drop",
            "Access",
            "FieldsMoved",
            "MacroInput",
            "Constructed",
            "StaticCopy",
            "StaticInit",
            "Output",
            "TestRead",
            "Caption",
            "Join",
        ]
        .map(str::to_owned),
    );
    assert_eq!(done, expected);
}

#[test]
fn folded_switch_cannot_be_given_a_straight_line_caption() {
    // _13 = &'?10 _4 borrows q. But the same physical dot also
    // represents an end on a single successor of switchInt(move _17).
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "alias_d_other");
    let doc = Document::parse(&svg).unwrap();
    let n = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some("q@L13:dot:last_use+static_lend"))
        .unwrap();
    assert!(n
        .attribute("data-rv-effect")
        .unwrap()
        .contains("bb2[0]~bb4[0]"));
    assert!(!n.has_attribute(replay::TEXT));
    assert!(!n.has_attribute(replay::BRIEF));
    assert!(!n.has_attribute(replay::IDS));
    assert!(!n
        .attribute("class")
        .unwrap_or("")
        .contains("tooltip-trigger"));
}

#[test]
fn drawing_shows_partial_and_reference_identity_in_text() {
    // _3 = move (_1.0: String) leaves the parent incomplete, and
    // _19 = &mut _1 creates a reference slot, not another owned String.
    for (fixture, mark, shape) in [
        (
            "c4_14_partial_move_field",
            "p@L9-10:line:full_privilege",
            "you can’t use p as a whole",
        ),
        (
            "c4_06_nll_shared_then_mut",
            "r3@L6-7:line:full_privilege",
            "holds a mutable reference",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, _) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark))
            .unwrap();
        assert!(!n.has_attribute("data-rv-shape"));
        assert!(n.attribute(replay::TEXT).unwrap().contains(shape));
    }
}

#[test]
fn arm_entry_must_be_the_exact_switch_successor() {
    // alternatives: '?8 (ra) includes bb4 but excludes bb6, '?9 (rb)
    // includes bb6 but excludes bb4. bb3[11] switches directly to these.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    for (mark, edge, holder) in [
        ("a@b14_p5@L79:dot", "bb3[11] -> bb6[0]", "ra"),
        ("b@b14_p5@L76:dot", "bb3[11] -> bb4[0]", "rb"),
    ] {
        let matching: Vec<_> = rows
            .iter()
            .filter(|r| r["mark"].as_str().unwrap().starts_with(mark))
            .collect();
        assert_eq!(matching.len(), 1);
        let r = matching[0];
        assert_eq!(r["arm"], edge);
        assert_eq!(r["fact"]["kind"], "End");
        assert_eq!(r["fact"]["loan"]["receiver"]["name"], holder);
        for key in ["explain", "brief"] {
            let label = if holder == "ra" {
                "In the else branch, "
            } else {
                "When flag is true, "
            };
            assert!(r[key].as_str().unwrap().starts_with(label));
        }
    }
}

#[test]
fn indexed_lenders_keep_projection_and_first_recipient() {
    // element_loans: _1 = [move _2, move _3] from two String::from returns.
    // _5 = &_1[_6], _8 = &_1[_9], _4 = (move _5, move _8).
    // The loans have distinct origins even though both borrow from data.
    check(
        "aggregate_hold_end_1941",
        &[
            (
                "String::from>data@b16_p0@L109:",
                "The value returned by String::from moves to data[0].",
                "Move from String::from’s result to data[0].",
            ),
            (
                "String::from>data@b16_p0@L109:",
                "The value returned by String::from moves to data[1].",
                "Move from String::from’s result to data[1].",
            ),
            (
                "data@b16_p0>pair@b16_p3.0@",
                "pair.0 receives an immutable reference to the indexed element of data.",
                "The indexed element of data borrowed for pair.0 (immutable).",
            ),
            (
                "data@b16_p0>pair@b16_p3.1@",
                "pair.1 receives an immutable reference to the indexed element of data.",
                "The indexed element of data borrowed for pair.1 (immutable).",
            ),
            (
                "data@b16_p0@L113:dot",
                "created for pair.0 ends here.",
                "created for pair.1 ends on return from read.",
            ),
        ],
        &[
            "pair.0 receives an immutable reference to data.",
            "pair.1 receives an immutable reference to data.",
        ],
    );
}

#[test]
fn elaborated_field_destructor_is_not_a_whole_drop() {
    // After move (_1.0: String), the normal ElaborateDrops ladder
    // runs drop((_1.1: String)), not drop(_1).
    check(
        "struct_partial_move_two",
        &[(
            "p.nick@L9:dot",
            "The value in p.nick is dropped here.",
            "p.nick dropped.",
        )],
        &[
            "Drop p.name.",
            "Drop p.age.",
            "\"Drop p.\"",
            "Rust drops the value in p here.",
        ],
    );
}
#[test]
fn exit_selects_a_specific_destructor() {
    // bb4[1] sets _0 before bb4[7] drops _2. The other paths
    // instead reach bb9[2], whose destructor is guarded by _11.
    check(
        "arm_value_after_early_exit_1501",
        &[
            (
                "s@L9:dot:exit_path_drop",
                "When c is true and r.is_empty() is true, s goes out of scope. Its resource is dropped.",
                "When c is true and r.is_empty() is true, s goes out of scope. Resource dropped.",
            ),
            (
                "s@L15:dot:owner_go_out_of_scope",
                "checks a drop flag and drops s",
                "s dropped if initialized.",
            ),
        ],
        &[],
    );
}

#[test]
fn permission_survives_every_path_to_the_stop() {
    // switchInt(move _2) -> [1: bb1, otherwise: bb6]. The selected
    // payload is a copy ((_1 as Some).0: u8), not a move. _1
    // remains initialized through the input to bb7 on both paths.
    check(
        "c6_06_if_let_copy",
        &[(
            "config_max@L2-3:line",
            "config_max owns its Option here. This value’s type implements Copy.",
            "config_max owns its Option. Its type is Copy.",
        )],
        &["config_max isn’t initialized on every path."],
    );
}

#[test]
fn census_requires_a_delivery_for_receipt_credit() {
    // longest writes _3 on return. A separate _print call takes
    // formatting arguments. Neither a store nor a source-only event
    // proves the latter transfer.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_07_longest_inner_scope", true);
    let rows = side["obligations"].as_array().unwrap();
    let stores: Vec<_> = rows
        .iter()
        .filter(|r| r["rule"] == "CENSUS.STORE")
        .collect();
    // The argument now has a full trace: _19 = &(*(_15.0)),
    // from the tuple at bb5[13] and the borrow at bb5[12].
    let argument = stores.iter().find(|r| r["mode"] == "argument").unwrap();
    let actual = &side["records"][argument["proof"].as_u64().unwrap() as usize];
    assert_eq!(actual["fact"]["kind"], "Borrow");
    assert_eq!(actual["fact"]["formatting"]["passed"]["local"], 19);
    assert_eq!(actual["fact"]["loan"]["source"]["name"], "result");
    assert_eq!(
        actual["route"],
        json!(["bb5[12]", "bb5[13]", "bb5[19]", "bb5[20]"])
    );
    assert_eq!(actual["delivery"], "bb5[20]");
    assert!(stores.iter().filter_map(|r| r["proof"].as_u64()).any(|i| {
        let record = &side["records"][i as usize];
        let fact = &record["fact"];
        fact["kind"] == "Result"
            && fact["callee"] == "longest"
            && fact["dest"]["name"] == "result"
            && !record["delivery"].is_null()
    }));
}

#[test]
fn no_read_after_a_conditional_move() {
    // third: s3 is consumed by one arm and not the other. Borrowing
    // s3 just after the join gives E0382, irrespective of c's value.
    check(
        "arm_value_after_early_exit_1501",
        &[(
            "s3@L38-40:line",
            "s3 may have been moved out on an earlier path, so you can’t read it here.",
            "s3 may have moved. No read here.",
        )],
        &["You can read the value in s3 here. s3 may have been moved"],
    );
}

#[test]
fn join_does_not_describe_the_replacement_as_unusable() {
    // moved_first: bb5[0] joins a moved and an initialized _4.
    // A flag gates the old drop before bb6[0] assigns _4 = move _5.
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "reassign_branch_value_1010");
    let same: Vec<_> = records
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("u@L32:dot:"))
        .collect();
    assert_eq!(
        same.iter()
            .map(|r| r["fact"]["kind"].as_str().unwrap())
            .collect::<Vec<_>>(),
        // Then what u gets on each of the two paths.
        ["Join", "Drop", "Store", "Handoff", "Handoff"]
    );
    assert!(same[0]["explain"]
        .as_str()
        .unwrap()
        .starts_with("At the join, "));
    assert!(same[0]["brief"]
        .as_str()
        .unwrap()
        .starts_with("At the join, "));
    assert_eq!(same[1]["fact"]["flag"], true);
    assert_eq!(same[2]["explain"], "u now owns a String.");
}

#[test]
fn closure_receiver_is_separate_from_captured_loan() {
    // _3 = &_1, _2 = <... as Fn<(i32,)>>::call(move _3, move _4).
    check(
        "c13_01_closure_param",
        &[
            (
                "add_one>y@",
                "y receives the value returned by add_one.",
                "y gets add_one’s result.",
            ),
            (
                "add_one@L3:call",
                "The call takes an immutable reference to the closure in add_one.",
                "add_one borrowed for the call (immutable).",
            ),
        ],
        &["parameter 2 of add_one", "returned by call."],
    );
    // _3 borrows _1 for the capture. _5 and _8 each borrow the
    // closure _2 for separate FnMut::call_mut receiver arguments.
    check(
        "c13_03_fnmut_counter",
        &[
            (
                "count>inc@",
                "captures a mutable reference to count",
                "inc captures a mutable reference to count.",
            ),
            (
                "inc@L4:call",
                "mutable reference to the closure in inc",
                "inc borrowed for the call (mutable, requires mut on inc).",
            ),
            (
                "count@L5:dot",
                "borrow of count ends when inc returns.",
                "The mutable borrow of count ends on return from inc.",
            ),
        ],
        &["parameter 2 of inc", "when call_mut returns."],
    );
}

#[test]
fn merged_uncertainty_does_not_describe_a_break_leg() {
    // for_loop reinitializes _2 at bb16[0], before the break.
    // At bb19[0] it joins the zero-iteration exit. A read immediately
    // before break compiles, but a read after the loop gets E0382.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/loop_always_breaks_1467");
    let doc = Document::parse(&svg).unwrap();
    for id in [
        "a@L19-20:branch_line:full_privilege",
        "e@L65-67:branch_line:full_privilege",
        "x@b13_p1@L149-150:branch_line:full_privilege",
    ] {
        let mut found = false;
        for node in doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(id))
        {
            found = true;
            assert!(!node
                .attribute(replay::TEXT)
                .unwrap_or("")
                .contains("can’t read"));
            assert!(!node
                .attribute(replay::BRIEF)
                .unwrap_or("")
                .contains("No read"));
        }
        assert!(found, "{id}");
    }
}

#[test]
fn formatting_arguments_have_distinct_shared_loans() {
    // for_destructure_1390: _85 = (move _86, move _87), then
    // &_80 and &_81 reach separate display builders via fields 0, 1.
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "for_destructure_1390");
    for (source, field) in [("name", 0), ("n", 1)] {
        assert!(records.iter().any(|r| {
            let fact = &r["fact"];
            fact["kind"] == "Borrow"
                && fact["loan"]["source"]["name"] == source
                && fact["loan"]["kind"] == "Shared"
                && fact["formatting"]["mac"] == "println"
                && fact["formatting"]["field"] == field
                && r["explain"].as_str().unwrap().contains(&format!(
                    "println! borrows {source} immutably for formatting."
                ))
                && r["brief"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("println! borrows {source} immutably."))
        }));
    }
    // In c8_16_as_str the other loan is passed to as_str. Its region
    // survives the print, but it is not a formatting argument.
    let (_, records) = render(dir.path(), "c8_16_as_str");
    assert!(records.iter().any(|r| {
        let fact = &r["fact"];
        fact["kind"] == "Borrow"
            && fact["loan"]["source"]["name"] == "s"
            && fact["formatting"].is_null()
    }));
}

#[test]
fn folded_borrows_keep_the_field_and_ordinal() {
    // summarize: _5 = &'?3 ((*_1).0: String), _6 = &'?4 ((*_1).1: String).
    // Both regions end on return from format, bb3[4] -> bb4[0].
    // The parent records the caller boundary. Each field carries
    // its own end, on the same edge and with the same ordinal.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_03_trait_impl");
    let fields: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb3[4], bb4[0])")
        .collect();
    assert_eq!(fields.len(), 2);
    assert_ne!(fields[0]["node"], fields[1]["node"]);
    for (field, issue, r) in [
        ("self.username", "bb0[4]", fields[0]),
        ("self.content", "bb0[6]", fields[1]),
    ] {
        assert_eq!(r["fact"]["loan"]["issue"], issue);
        assert_eq!(r["mark"],format!("{field}@L12:dot:static_lend+static_reacquire"));
        for style in ["explain", "brief"] {
            assert!(r[style].as_str().unwrap().contains(field));
        }
    }
}

#[test]
fn folded_guard_requires_both_exits_of_the_real_borrow() {
    // The real Ref at bb5[1] is in '?6, the shallow fake Ref at
    // bb5[2] in '?7. '?6 = {bb5[1..=7], bb6[0..=3]}.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c6_10_match_guard", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["region"] == 6)
        .unwrap();
    assert_eq!(
        r["witness"],
        "Union([Edge(bb5[7], bb7[0]), Edge(bb6[3], bb6[4])])"
    );
    assert_eq!(r["fact"]["loan"]["issue"], "bb5[1]");
    for style in ["explain", "brief"] {
        assert!(r[style].as_str().unwrap().contains("both paths"));
    }
    assert!(rows.iter().all(|r| r["fact"]["loan"]["issue"] != "bb5[2]"));
    let mut covered = BTreeSet::new();
    for o in side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["proof"] == r["id"])
    {
        assert_eq!(o["role"], "BorrowEnd");
        covered.insert(o["member"].as_u64().unwrap());
    }
    assert_eq!(covered, BTreeSet::from([0, 1]));
}

#[test]
fn folded_panic_exit_does_not_make_the_normal_edge_universal() {
    // '?13 = {bb2[14..=29], bb5[0..=18]}. The asserted right hand
    // operand is (*_2). The failure call unwinds to bb7, never returns.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c15_01_box_deref",true);
    let rows=side["records"].as_array().unwrap();
    let same: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["loan"]["issue"] == "bb2[14]")
        .collect();
    assert_eq!(same.len(), 2);
    assert_eq!(same[0]["fact"]["kind"], "Borrow");
    let internal=side["internal"].as_array().unwrap().iter().find(|r|
        r["fact"]["kind"]=="MacroInput" && r["fact"]["loan"]["issue"]=="bb2[14]").unwrap();
    assert_eq!(internal["witness"], "Point(At(bb5[18]))");
    assert_eq!(internal["fact"]["arg"], 2);
    assert!(internal["cue"].to_string().contains("AssertFailure"));
    assert!(internal["cue"].to_string().contains("AssertSuccess"));
    assert_eq!(same[1]["fact"]["kind"], "End");
    assert_eq!(
        same[1]["witness"],
        "Union([Edge(bb2[29], bb4[0]), Edge(bb5[18], bb7[0])])"
    );
    assert!(same[1]["brief"].as_str().unwrap().contains("*y"));
    assert!(!same[1]["explain"].as_str().unwrap().contains("returns"));
}

#[test]
fn imaginary_predecessor_is_not_another_visit() {
    // '?2 includes bb7[0] but excludes bb8[0]. bb7's edge to bb8
    // is imaginary. Only the None edge actually enters bb8.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_03_vec_get_match");
    let end = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[6], bb8[0])")
        .unwrap();
    assert_eq!(end["arm"], "bb5[6] -> bb8[0]");
    assert_eq!(end["fact"]["loan"]["issue"], "bb3[6]");
    assert!(rows.iter().all(|r| r["witness"] != "Edge(bb7[0], bb8[0])"));
}

#[test]
fn caller_and_reborrow_boundaries_are_distinct() {
    // change: _3 = &'?3 mut (*_1). push_str(move _3, move _4)
    // returns to bb1. _1 is the parameter, not a local loan.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_13_change_then_use");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == "some_string"
        })
        .unwrap();
    assert_eq!(r["witness"], "Edge(bb0[7], bb1[0])");
    assert_eq!(r["fact"]["boundary"]["Reborrow"]["issue"], "bb0[2]");
    assert!(r["brief"].as_str().unwrap().contains("direct use"));
    assert!(rows.iter().any(|other| other["fact"]["kind"] == "End"
        && other["fact"]["loan"]["source"]["name"] == "*some_string"
        && other["node"] == r["node"]));
    assert!(rows.iter().all(|other| other["fact"]["kind"] != "End"
        || other["fact"]["loan"]["source"]["name"] != "some_string"));
}

#[test]
fn caller_uses_end_on_different_edges_of_short_circuit() {
    // Both width reads precede switchInt(_3). Height is read only in
    // bb1, from (*_1).1 and (*_2).1 respectively.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_09_can_hold");
    for (parameter, edges) in [
        (
            "self",
            "Union([Edge(bb0[6], bb2[0]), Edge(bb1[3], bb1[4])])",
        ),
        (
            "other",
            "Union([Edge(bb0[6], bb2[0]), Edge(bb1[5], bb1[6])])",
        ),
    ] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == parameter
            })
            .unwrap();
        assert_eq!(r["witness"], edges);
        assert_eq!(r["fact"]["boundary"], "Both");
        assert!(!r["explain"].as_str().unwrap().contains("borrow ends"));
    }
}

#[test]
fn caller_use_of_the_mutable_parameter_can_be_a_write() {
    // reset: ((*_1).0: u32) = const 0_u32. No subsequent uses of _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "x02_mut_self_field_assign_plain");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary")
        .unwrap();
    assert_eq!(r["fact"]["boundary"], "Direct");
    assert_eq!(r["fact"]["holder"]["name"], "self");
    assert_eq!(r["witness"], "Edge(bb0[0], bb0[1])");
    assert_eq!(r["mark"],"self@L7:dot:hold_end+write_through_ref");
    assert!(rows.iter().any(|other| other["mark"]=="self.n@L7:dot:acquire"
        && other["fact"]["kind"] == "WriteThrough"
        && other["witness"]==r["witness"]
        && other["order"][1].as_u64() < r["order"][1].as_u64()));
}

#[test]
fn return_of_an_argument_does_not_end_the_callers_loan() {
    // longest: len on _5, _7 ends the reborrows, then _0 = copy _1
    // or _0 = copy _2. The two inputs share a lifetime, not a slot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_06_longest");
    for (parameter, issue) in [("x", "bb0[3]"), ("y", "bb1[3]")] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == parameter
            })
            .unwrap();
        let before = rows
            .iter()
            .find(|v| {
                v["fact"]["kind"] == "End"
                    && v["fact"]["loan"]["issue"] == issue
                    && v["body"] == r["body"]
            })
            .unwrap();
        assert!(before["id"].as_u64() < r["id"].as_u64());
        assert_eq!(before["fact"]["returning"]["Named"], "len");
        assert_eq!(r["fact"]["boundary"], "Both");
    }
}

#[test]
fn borrow_precedes_the_switch_even_without_a_fork_sample() {
    // _4 = &'?4 _1 precedes discriminant((*_4)) and the switch.
    // The None arm cannot suppress this common borrow.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c6_05_match_on_ref");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb2[4]")
        .unwrap();
    assert!(r["arm"].is_null());
    assert_eq!(r["fact"]["loan"]["source"]["name"], "opt");
    assert!(r["context"].as_str().unwrap().contains("Before(bb2[7])"));
}

#[test]
fn same_terminal_keeps_the_second_parse_end() {
    // sum: _... = &'?... (*_2), parse returns bb5[12] -> bb8.
    // Only the first parse's success path reaches the second.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "x15_question_in_main_style");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[12], bb8[0])")
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "*b");
    // That ? is on the line above and b's line has no other way in.
    assert!(r["label"].is_null());
    assert_eq!(r["fact"]["returning"]["Named"], "parse");
    assert!(rows.iter().any(|v| v["fact"]["kind"] == "CallerBoundary"
        && v["fact"]["holder"]["name"] == "b"
        && v["label"] == "When ? takes the early exit, "));
}

#[test]
fn reservation_for_an_array_precedes_unsizing() {
    // _5 = &'?2 mut _1. _4 = move _5 as &mut [i32] by Unsize.
    // The first use of _5 is the cast, not sort_by_key(move _4, ...).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_11_sort_by_key_fnmut");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Reserve" && r["fact"]["loan"]["issue"] == "bb0[9]")
        .unwrap();
    assert_eq!(r["fact"]["slice_coercion"], true);
    assert!(r["evidence"]
        .as_str()
        .unwrap()
        .contains("activation bb0[10]"));
    assert_eq!(r["phrase"]["SliceFor"]["callee"],"sort_by_key");
    assert!(rows.iter().any(|x|x["node"]==r["node"] && x["phrase"]=="Coercion"
        && x["fact"]["loan"]==r["fact"]["loan"]
        && x["fact"]["site"]["SliceInput"]["at"]=="bb0[17]"
        && x["fact"]["site"]["SliceInput"]["argument"]==1
        && x["explain"]=="as a slice (requires mut on list)."));
    assert!(rows.iter().any(|x|x["fact"]["usage"]["Environment"]["passed"]["callee"]=="sort_by_key"
        && x["fact"]["usage"]["Environment"]["passed"]["argument"]==2
        && x["fact"]["usage"]["Environment"]["passed"]["at"]=="bb0[17]"
        && x["explain"].as_str().unwrap().contains("is passed to sort_by_key")
        && x["brief"].as_str().unwrap().contains("sort_by_key receives a closure")));
}

#[test]
fn unused_caller_parameter_has_no_last_read() {
    // The default method calls String::from with a constant, then
    // returns. It has no use of the argument _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_04_trait_default");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary" && r["fact"]["boundary"] == "Unused")
        .unwrap();
    assert_eq!(r["fact"]["holder"]["name"], "self");
    assert_eq!(r["witness"], "Point(Before(bb1[0]))");
    assert_eq!(r["brief"], "self isn’t used.");
    assert!(rows
        .iter()
        .all(|other| other["body"] != r["body"] || other["fact"]["kind"] != "LastUse"));
}

#[test]
fn formatting_borrows_the_parameter_slot() {
    // notify: _6 = &'?3 _1, not &(*_1). The formatter receives
    // a reference to the parameter, itself an &impl Display.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_05_impl_trait_param");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "CallerBoundary")
        .unwrap();
    assert_eq!(r["fact"]["boundary"]["BorrowSlot"]["issue"], "bb0[5]");
    assert_eq!(r["witness"], "Edge(bb2[4], bb3[0])");
}

#[test]
fn arrivals_precede_new_borrows_on_the_selected_leg() {
    // arms: 1 -> bb4, then falseEdge(real:bb5, ...), _... = &s.
    // The old mutable borrow ends at entry, before the shared Ref.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1662_arm_loan_kinds");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "End"
                && r["witness"] == "Edge(bb1[10], bb4[0])"
                && r["fact"]["loan"]["kind"] == "Mutable"
        })
        .unwrap();
    assert!(rows.iter().any(|v| v["node"] == r["node"]
        && v["arm"] == r["arm"]
        && v["witness"] == "Point(At(bb5[1]))"
        && v["fact"]["kind"] == "Borrow"
        && v["fact"]["loan"]["kind"] == "Shared"
        && v["id"].as_u64() > r["id"].as_u64()));
}

#[test]
fn explicit_variant_label_belongs_to_the_selected_edge() {
    // The switch on discriminant(third) selects None (0) at bb8.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_03_vec_get_match");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb5[6], bb8[0])")
        .unwrap();
    assert_eq!(r["label"], "In the None arm, ");
    assert_eq!(r["cue"]["Enum"]["value"], "0");
    for style in ["explain", "brief"] {
        assert!(r[style].as_str().unwrap().starts_with("In the None arm, "));
    }
}

#[test]
fn closure_print_borrows_the_captured_field_in_its_own_body() {
    // main bb3[6] moves list directly into field 0. Another main
    // takes &_1 at bb3[4] and populates field 0 from _5 at bb3[5].
    // The respective child uses _1.0 and *(*_1).0. Both regions
    // exclude bb3[0] on return from _print inside the closure.
    for (file, at, via, projection) in [
        (
            "c13_04_thread_spawn_move",
            "bb3[6]",
            Value::Null,
            json!([{"field":0}]),
        ),
        (
            "c13_12_closure_borrow_then_use",
            "bb3[5]",
            json!("bb3[4]"),
            json!(["deref",{"field":0},"deref"]),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), file);
        let inner: Vec<_> = rows.iter().filter(|r| !r["capture"].is_null()).collect();
        let owned=via.is_null();
        assert_eq!(inner.len(),if owned {3}else{2});
        if owned{
            assert_eq!(inner[2]["fact"]["kind"],"Drop");
            assert_eq!(inner[2]["witness"],"Point(At(bb3[5]))");
        }
        for r in &inner {
            assert_ne!(r["body"], r["capture"]["outer"]);
            assert_eq!(r["capture"]["field"], 0);
            assert_eq!(r["capture"]["column"]["local"], 1);
            assert_eq!(r["capture"]["via_ref"], via);
            assert_eq!(r["capture"]["aggregate"], at);
            let subject=if r["fact"]["kind"]=="Drop" {&r["fact"]["place"]}else{&r["fact"]["loan"]["source"]};
            assert_eq!(subject["id"]["projection"], projection);
            assert_eq!(subject["name"], "the captured list");
            assert!(r["mark"].as_str().unwrap().starts_with("list@"));
            for key in ["brief", "explain"] {
                assert!(r[key].as_str().unwrap().starts_with("Inside the closure, "));
            }
        }
        assert_eq!(inner[0]["fact"]["kind"], "Borrow");
        assert_eq!(inner[0]["witness"], "Point(At(bb0[4]))");
        assert_eq!(inner[1]["fact"]["kind"], "End");
        assert_eq!(inner[1]["witness"], "Edge(bb2[4], bb3[0])");
    }
}

#[test]
fn reference_parameter_copy_and_return_of_its_consumer() {
    // The closure body copies _2 into _3, then calls Add::add(move
    // _3, const 1). There is no further direct use of _2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_06_iter_map_collect");
    let r = rows
        .iter()
        .find(|r| r["fact"]["boundary"]["Staged"]["read"] == "bb0[1]")
        .unwrap();
    assert_eq!(r["fact"]["holder"]["name"], "x");
    assert_eq!(r["fact"]["boundary"]["Staged"]["callee"], "add");
    assert_eq!(r["witness"], "Edge(bb0[2], bb1[0])");
    assert_eq!(r["last_read"], "bb0[1]");
    for style in ["explain", "brief"] {
        assert_eq!(
            rows.iter()
                .filter(|v| v["node"] == r["node"])
                .map(|v| v[style]
                    .as_str()
                    .unwrap()
                    .to_lowercase()
                    .matches("last direct use of x")
                    .count())
                .sum::<usize>(),
            1
        );
    }
}

#[test]
fn selected_exit_keeps_each_retiring_participant() {
    // The early return is bb12, selected by Eq(copy item, 32_u8).
    // Both '?3 and '?4 include bb10[8] and exclude bb12[0].
    // The &str variant then borrows *s afresh, at bb12[4].
    for file in ["c4_07_first_word_loop", "c4_09_first_word_str"] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), file);
        let ends: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "End" && r["witness"] == "Edge(bb10[8], bb12[0])")
            .collect();
        // Only the actual input s has an observable end here.
        // The iterator autoref through bytes is classified below.
        assert_eq!(ends.len(), 1);
        assert!(!rows.iter().any(|r|r["mark"].as_str().unwrap().starts_with("bytes@L5:")));
        for (end, src) in ends.iter().zip(["*s"]) {
            assert_eq!(end["fact"]["loan"]["source"]["name"], src);
            assert_eq!(end["label"], "When item == b' ', ");
            assert!(end["evidence"].as_str().unwrap().contains("no real path from bb12[0] back to bb10[8]"));
            assert_eq!(end["arm"], "bb10[8] -> bb12[0]");
            assert!(end["mark"]
                .as_str()
                .unwrap()
                .starts_with(&format!("{}@",src.trim_start_matches('*'))));
        }
        assert!(rows.iter().any(|v| v["node"] == ends[0]["node"]
            && v["fact"]["kind"] == "CallerBoundary"
            && v["id"].as_u64() > ends[0]["id"].as_u64()));
    }
}

#[test]
fn iterator_none_releases_the_input_and_the_result_reborrow() {
    // _2 = as_bytes(move _3), _8 = &'?4 (*_2). no item arrives
    // into bb9. The real successor bb11 excludes both '?3 and '?4.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "c4_07_first_word_loop",true);
    let rows=side["records"].as_array().unwrap();
    let ends=side["obligations"].as_array().unwrap().iter()
        .filter(|x|!x["c8"].is_null() && x["proof"].is_null()).collect::<Vec<_>>();
    assert_eq!(ends.len(),2);
    for r in ends{
        assert_eq!(r["role"],"BorrowEnd");
        assert_eq!(r["c8"]["issue"],"bb1[7]");
        assert_eq!(r["c8"]["calls"],json!(["bb1[8]","bb2[1]","bb3[1]"]));
        assert!(r["proof"].is_null());
    }
    assert!(!svg.contains("bytes@L7:dot") && !svg.contains("bytes@L5:dot"));
    let end=rows.iter().find(|r|r["witness"]=="Edge(bb9[0], bb11[0])" &&
        r["fact"]["loan"]["source"]["name"]=="*s").unwrap();
    assert!(end["mark"].as_str().unwrap().starts_with("s@b3_p0@L7:dot"));
    assert_eq!(end["label"], "When the loop runs out of items, ");
    assert_eq!(rows.iter().filter(|r|r["mark"].as_str().unwrap().starts_with("bytes@L9:dot")
        && r["fact"]["kind"]=="StorageEnd").count(),2);
    assert!(rows.iter().any(|r|r["mark"].as_str().unwrap().starts_with("bytes@L3:dot")
        && matches!(r["fact"]["kind"].as_str(),Some("LastUse"|"DirectLimit"))));
}

#[test]
fn folded_question_does_not_put_a_failure_on_the_common_borrow() {
    // Borrow bb0[6] precedes Try::branch. bb7[1] is residual-only.
    // The early release and common prefix share one physical dot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c9_04_question_option");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["source"]["name"] == "*v"
                && r["witness"] == "Point(At(bb0[6]))"
        })
        .unwrap();
    assert!(r["label"].is_null());
    assert!(rows
        .iter()
        .filter(|v| v["node"] == r["node"])
        .all(|v| v["fact"]["kind"] != "End" && v["arm"].is_null()));
    assert!(rows.iter().any(|v| v["fact"]["kind"] == "End"
        && v["label"].is_null() && v["cue"]["Enum"]["choice"]=="Continue"
        && v["arm"]=="bb3[3] -> bb6[0]"
        && v["witness"] == "Edge(bb6[9], bb6[10])"));
}

#[test]
fn qualified_payload_borrow_keeps_its_receiver_and_deref() {
    // deref_payload: bb3[1] _7 = &'?10 (*(((_2.0) as Some).0)).
    // The region excludes bb6 after _print at bb5[4].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_part_loan_titles");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["receiver"]["name"] == "x"
                && r["fact"]["loan"]["issue"] == "bb3[1]"
                && r["witness"] == "Edge(bb5[4], bb6[0])"
        })
        .unwrap();
    assert_eq!(r["label"], "In the Some arm, ");
    for style in ["brief", "explain"] {
        let sentence = r[style].as_str().unwrap();
        assert!(sentence.contains("the value behind the Some part of s.v"));
        assert!(sentence.split_whitespace().count() <= 25);
    }
}

#[test]
fn switch_literals_and_integer_complements_name_the_selected_arm() {
    // _3 is a remainder, not an enum discriminant. Its switch
    // selects bb4 for 0 and bb5 for 1, leading to bb7 and bb6.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_11_unreachable_arm");
    for (arm, label) in [
        ("bb2[3] -> bb4[0]", "In the 0 arm, "),
        ("bb2[3] -> bb5[0]", "In the 1 arm, "),
    ] {
        assert!(rows.iter().any(|r| r["arm"] == arm && r["label"] == label));
    }
    // _4 = Ne(move _5, const 0_i32). False selects bb8.
    let (_, rows) = render(dir.path(), "m_14_while_counter");
    // Keep both MIR decisions even when the source has one loop
    // body and the only exit leads to the common end of scope.
    for (edge, value, comparison, label) in [
        ("bb2[4] -> bb8[0]",false,"==",Value::Null),
        ("bb2[4] -> bb3[0]",true,"!=",json!("On each pass, ")),
    ] {
        let records=rows.iter().filter(|r| r["arm"]==edge).collect::<Vec<_>>();
        assert!(!records.is_empty());
        for r in records {
            let cue=&r["cue"]["Comparison"];
            assert_eq!(cue["written"],"number != 0");
            assert_eq!(cue["value"],value);
            assert_eq!(cue["condition"][1],comparison);
            assert_eq!(r["label"],label);
            if !value { assert_eq!(r["explain"],"number goes out of scope."); }
        }
    }
}

#[test]
fn possible_loan_requires_different_incoming_states() {
    // conditional: _6 = &'?8 _2 only in bb4. bb5 instead borrows
    // _3 at bb5[1]. Both regions include bb7[6], neither includes
    // bb8[0]. _10 = &'?11 _4 *after* the merge is unconditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let ends: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb7[6], bb8[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["possible"]["join"] == "bb6[0]"
        })
        .collect();
    for (src, present, absent) in [("a", "bb4[1]", "bb5[4]"), ("b", "bb5[4]", "bb4[1]")] {
        let r = ends
            .iter()
            .find(|r| r["fact"]["loan"]["source"]["name"] == src)
            .unwrap();
        assert_eq!(r["fact"]["possible"]["present"], present);
        assert_eq!(r["fact"]["possible"]["absent"], absent);
        assert!(r["arm"].is_null());
        for style in ["brief", "explain"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains("possible immutable borrow"));
        }
        assert!(rows.iter().any(|v| v["body"] == r["body"]
            && v["witness"] == r["witness"]
            && v["fact"]["loan"]["source"]["name"] == "c"
            && v["fact"]["possible"].is_null()));
    }
}

#[test]
fn unused_slot_keeps_both_abi_boundaries_and_later_numbers() {
    // The empty body has _1: &String, then _0 = () and return.
    // store_second has _: &mut ..., second: &mut ... and src: &... .
    // The unnamed first slot must not become the second slot.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["boundary"] == "Unused"
                && r["witness"] == "Point(Before(bb0[1]))"
                && r["fact"]["holder"]["name"] == "parameter 1"
        })
        .unwrap();
    assert!(rows.iter().any(|v| v["node"] == r["node"]
        && v["fact"]["kind"] == "Parameter"
        && v["witness"] == "Point(Before(bb0[0]))"
        && v["id"].as_u64() < r["id"].as_u64()));
    let (_, rows) = render(dir.path(), "alias_d_other");
    for (slot, name) in [(0, "parameter 1"), (1, "second"), (2, "src")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "CallerBoundary" && r["fact"]["holder"]["name"] == name)
            .unwrap();
        assert_eq!(r["fact"]["slot"], slot);
        assert_eq!(
            r["fact"]["boundary"],
            if slot == 0 { "Unused" } else { "Direct" }
        );
    }
}

#[test]
fn no_later_alias_use_in_the_selected_tuple_arm() {
    // tuple_arms: _4 = (move _5, move _6), references to o and p.
    // First discriminant selects Some, second None. _10 = move _1,
    // FakeRead(_10), then no actual use of either m or m2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_local_ref_caller_end_1502");
    let r = rows
        .iter()
        .find(|r| r["fact"]["boundary"]["Alias"]["read"] == "bb6[3]")
        .unwrap();
    assert_eq!(r["fact"]["boundary"]["Alias"]["alias"]["name"], "m2");
    assert_eq!(r["fact"]["holder"]["name"], "m");
    assert_eq!(r["label"], "In the (Some, None) arm, ");
    assert_eq!(r["witness"], "Edge(bb6[4], bb6[5])");
    assert!(r["brief"].as_str().unwrap().contains("m or m2"));
    assert!(!r["explain"].as_str().unwrap().contains("borrow ends"));
}

#[test]
fn reassigning_the_pointer_is_not_an_alternative_issue() {
    // branch: _5 = &'?7 (*_4) before the conditional. One side
    // assigns _4 = move _8 but keeps _5. Losing the path through
    // _4 in Borrows does not make the initial issue conditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "reborrow_outlives_repoint_1182");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["source"]["name"] == "*w"
                && r["fact"]["loan"]["issue"] == "bb2[5]"
                && r["fact"]["loan"]["receiver"]["name"] == "kept"
        })
        .unwrap();
    assert!(!rows.iter().any(|v| v["body"] == r["body"]
        && v["fact"]["kind"] == "End"
        && v["fact"]["loan"]["issue"] == "bb2[5]"
        && v["witness"] == "Edge(bb8[4], bb9[0])"));
}

#[test]
fn terminal_proposal_cannot_suppress_common_reservation() {
    // bb1[3] reserves before the Try::branch switch. The same dot
    // also carries a residual-only end and exit destruction.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "fub3_reserved_end");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Reserve"
                && r["fact"]["loan"]["source"]["name"] == "out"
                && r["fact"]["loan"]["issue"] == "bb1[3]"
        })
        .unwrap();
    assert!(r["label"].is_null());
    assert!(r["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb5[0], bb7[0])"));
}

#[test]
fn return_components_distinguish_separate_copies_of_the_same_binding() {
    // square: _2 = copy _1, _3 = copy _1, then
    // _0 = Rectangle { width: move _2, height: move _3 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_08_assoc_fn_square", true);
    let rows = side["records"].as_array().unwrap();
    for (index, read, name) in [(0, "bb0[1]", "width"), (1, "bb0[3]", "height")] {
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Copy"
                    && r["fact"]["source"]["name"] == "size"
                    && r["route"] == json!([read, "bb0[4]"])
            })
            .unwrap();
        assert_eq!(r["role"], "arrow");
        let part = &r["fact"]["to"]["Place"];
        assert_eq!(
            part["id"],
            json!({"local":0,"projection":[{"field":index}]})
        );
        assert_eq!(part["components"][0]["Field"]["field"], name);
        for style in ["explain", "brief"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains(&format!("field {name} of the return value")));
        }
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "copy"));
    }
    assert!(rows
        .iter()
        .all(|r| r["explain"] != "This copies the value in size."));
}

#[test]
fn implicit_return_and_named_component_are_distinct_result_edges() {
    // summarize: _0 = String::from(...) -> bb1. In main the same
    // function supplies a temporary for Article { title: move _2 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_04_trait_default");
    let returned = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["id"]["local"] == 0)
        .unwrap();
    assert_eq!(returned["witness"], "Edge(bb0[0], bb1[0])");
    assert_eq!(returned["brief"], "String::from’s result is returned.");
    let title = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == "a.title")
        .unwrap();
    assert_eq!(title["route"], json!(["bb0[2]", "bb1[0]"]));
    assert_eq!(
        title["fact"]["dest"]["components"][0]["Field"]["adt"],
        "Article"
    );
}

#[test]
fn nested_scratch_products_preserve_each_projection() {
    // array: _8 = &'?5 (*_3), _5 = (move _6, move _8), _4 = [move _5].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_operand_loans_1657");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow" && r["route"] == json!(["bb0[16]", "bb0[17]", "bb0[20]"])
        })
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "*r");
    let to = &r["fact"]["to"]["Place"];
    assert_eq!(to["name"], "refs[0].1");
    assert_eq!(
        to["components"],
        json!([{"Array":{"index":0,"length":1}},{"Tuple":1}])
    );
    assert_eq!(to["ty"], "SharedRef");
}

#[test]
fn index_reborrow_names_the_consumer_without_identifying_the_two_loans() {
    // Each shared input to Index::index returns a new reference
    // which is in turn reborrowed. Both input regions end at the
    // same call, yet one supplies hello and the other world.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_08_string_slices");
    for (name, issue, call, temp, store) in [
        ("hello", "bb1[4]", "bb1[7]", 3, "bb2[2]"),
        ("world", "bb2[7]", "bb2[10]", 7, "bb3[2]"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["role"] == "arrow" && r["route"] == json!([issue, call, store]))
            .unwrap();
        let proof = &r["fact"]["via"]["Selection"];
        assert_eq!(proof["operation"], "Index");
        assert_eq!(
            proof["selected"],
            json!({"local":temp,"projection":["deref"]})
        );
        assert_eq!(proof["reborrow"], true);
        assert_eq!(r["fact"]["dest"]["name"], name);
        let end = rows
            .iter()
            .find(|r| r["witness"] == "Edge(bb6[4], bb7[0])" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(end["fact"]["purpose"]["selection"], *proof);
        assert!(end["fact"]["loan"]["receiver"].is_null());
        for style in ["brief", "explain"] {
            assert!(end[style]
                .as_str()
                .unwrap()
                .contains(&format!("used for {name}")));
        }
    }
}

#[test]
fn indexing_may_copy_the_referent_instead_of_the_vector() {
    // bb3: _6 = &_1, _5 = Index::index(move _6, const 0_usize)
    // bb4: _4 = copy (*_5). The arrow starts at _1, not _5.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_07_vec_index_copy");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "v>first@L3:arrow:copy")
        .unwrap();
    assert_eq!(r["route"], json!(["bb3[5]", "bb3[6]", "bb4[0]"]));
    assert_eq!(r["witness"], "Edge(bb3[6], bb4[0])");
    assert_eq!(r["fact"]["via"]["Selection"]["reborrow"], false);
    assert_eq!(
        r["explain"],
        "first gets a copy of the value selected by indexing v."
    );
}

#[test]
fn selected_payload_requires_both_the_return_and_the_extraction_leg() {
    // bb5[3] _5 = pop(move _6) -> bb6. switchInt(move _7)
    // selects bb7 for 1, then bb8[1] _8 = copy ((_5 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "m_05_while_let_pop", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["mark"] == "pop>top@L3:arrow:copy")
        .unwrap();
    assert_eq!(r["route"], json!(["bb5[3]", "bb6[3]", "bb7[0]", "bb8[1]"]));
    assert_eq!(r["arm"], "bb6[3] -> bb7[0]");
    assert_eq!(
        r["fact"]["via"]["Payload"]["source"],
        json!({"local":5,"projection":[{"downcast":1},{"field":0}]})
    );
    assert_eq!(
        r["explain"],
        "On each pass, top receives a copy of the payload from pop’s result."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Result"
            && o["proof"] == r["id"]
            && o["stmt"].is_null()
            && o["result_arrow"] == json!([3, 2])));
}

#[test]
fn only_the_outer_macro_result_initializes_the_binding() {
    // _1 = box_assume_init_into_vec_unsafe(move _2) -> bb3.
    // _5 = format(move _6) -> bb8. Only _4 = must_use(move _5)
    // writes the user binding, with successful return to bb9.
    let dir = tempfile::tempdir().unwrap();
    for (program, origin, call, normal, name) in [
        ("c8_07_vec_index_copy", "Vector", "bb2[1]", "bb3[0]", "v"),
        ("c8_10_format_macro", "Formatted", "bb8[3]", "bb9[0]", "s"),
    ] {
        let (_, side) = render_with_census(dir.path(), program, true);
        let rows: Vec<_> = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| !r["fact"]["origin"][origin].is_null())
            .collect();
        assert_eq!(rows.len(), 1);
        let r = rows[0];
        assert_eq!(r["role"], "dot");
        assert_eq!(r["witness"], format!("Point(AfterNormal({call}))"));
        assert_eq!(r["fact"]["origin"][origin]["normal"], normal);
        assert_eq!(r["fact"]["dest"]["name"], name);
        for role in ["Transport", "Result"] {
            // Exactly one outer result and one whole receipt. Separate
            // indexed inputs can never count as a second whole vector.
            assert_eq!(
                side["obligations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|o| o["role"] == role
                        && o["proof"] == r["id"]
                        && o["operand_member"].is_null())
                    .count(),
                1
            );
        }
    }
}

#[test]
fn both_return_paths_reborrow_the_index_result_twice() {
    // Prefix: _23 = Index::index(move _24, ...), _22 = &(*_23),
    // _0 = &(*_22). Full range: _28, then _27, then _0.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_09_first_word_str");
    for (issue, call, first, ret, cue) in [
        (
            "bb12[4]",
            "bb12[10]",
            "bb13[2]",
            "bb13[3]",
            "When item == b' ', ",
        ),
        (
            "bb11[10]",
            "bb11[13]",
            "bb15[2]",
            "bb15[3]",
            "When the loop runs out of items, ",
        ),
    ] {
        let r = rows
            .iter()
            .find(|r| r["route"] == json!([issue, call, first, ret]))
            .unwrap();
        let proof = &r["fact"]["via"]["Selection"];
        assert_eq!(proof["through"], json!([first]));
        assert_eq!(proof["input"]["name"], "*s");
        assert_eq!(r["label"], cue);
        assert_eq!(r["fact"]["dest"]["id"]["local"], 0);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .contains("returns an immutable reference"));
    }
}

#[test]
fn a_call_result_can_supply_a_later_argument_through_a_reborrow() {
    // _8 = &_1, _7 = &(*_8), _6 = Deref::deref(move _7),
    // _5 = &(*_6), _4 = largest(move _5). The source doesn't
    // stand for the result or the formal parameter.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_01_largest_generic");
    let r = rows.iter().find(|r| r["fact"]["kind"] == "Relay").unwrap();
    assert_eq!(r["role"], "call");
    assert_eq!(
        r["fact"]["mode"]["Reborrow"]["source"]["name"],
        "number_list"
    );
    assert_eq!(r["fact"]["receiver"], "largest");
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["fact"]["passed"]["local"], 5);
    assert_eq!(r["witness"], "Edge(bb3[9], bb4[0])");
    assert_eq!(
        r["route"],
        json!(["bb3[7]", "bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]"])
    );
    // Only string1 goes through as_str. string2 is a reborrow
    // of the named reference itself, used as the second input.
    let (_, rows) = render(dir.path(), "c10_06_longest");
    let relays: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Relay")
        .collect();
    assert_eq!(relays.len(), 1);
    let r = relays[0];
    assert_eq!(r["route"], json!(["bb1[8]", "bb1[9]", "bb2[0]", "bb2[4]"]));
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["fact"]["receiver"], "longest");
    assert_eq!(r["fact"]["callee"], "as_str");
    let first = rows
        .iter()
        .find(|v| v["node"] == r["node"] && v["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(first["fact"]["loan"]["source"]["name"], "string1");
    assert!(first["id"].as_u64() < r["id"].as_u64());
}

#[test]
fn extract_the_correct_part_of_a_call_result() {
    // address = copy (_7.0: *const i32). n = copy (*(_10.1: &i32)).
    // The latter reads the referent, not the reference or whole tuple.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_reborrow_1657");
    let address = rows
        .iter()
        .find(|r| r["route"] == json!(["bb0[21]", "bb1[1]"]))
        .unwrap();
    let field = &address["fact"]["via"]["Projection"];
    assert_eq!(
        field["source"],
        json!({"local":7,"projection":[{"field":0}]})
    );
    assert_eq!(field["mode"], "Copy");
    let n = rows
        .iter()
        .find(|r| r["route"] == json!(["bb1[14]", "bb2[1]"]))
        .unwrap();
    assert_eq!(
        n["fact"]["via"]["Projection"]["source"],
        json!({"local":10,"projection":[{"field":1},"deref"]})
    );
    assert_eq!(
        n["explain"],
        "n gets a copy of the value behind the second field of unwrap’s result."
    );
    // bb11[1] _25 = unwrap(...). On the real successor of
    // bb12's false edge, _24 = move _25[0 of 1].
    let (_, rows) = render(dir.path(), "code_panel_colours_1189_1190");
    let w = rows
        .iter()
        .find(|r| r["route"] == json!(["bb11[1]", "bb13[1]"]))
        .unwrap();
    assert_eq!(w["fact"]["via"]["Projection"]["mode"], "Move");
    assert_eq!(w["brief"], "Move from element 0 of unwrap’s result to w.");
}

#[test]
fn direct_result_reads_can_cross_storage_cleanup_or_feed_a_field() {
    // opaque_reborrow: _7 = fallback(...); StorageDead(_8); _5 = &(*_7).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    let r = rows
        .iter()
        .find(|r| {
            r["route"] == json!(["bb4[3]", "bb5[1]"]) && r["fact"]["dest"]["name"] == "source"
        })
        .unwrap();
    assert_eq!(r["fact"]["via"], "Reborrow");
    assert_eq!(r["label"], "In the else branch, ");
    // _15 = longest(...), _14 = &(*_15), (_4.0: &String) = move _14.
    let (_, rows) = render(dir.path(), "alias_d_capture");
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb4[13]", "bb5[0]", "bb5[3]"]))
        .unwrap();
    assert_eq!(
        r["fact"]["dest"]["id"],
        json!({"local":4,"projection":[{"field":0}]})
    );
    assert_eq!(r["fact"]["via"], "Reborrow");
    assert_eq!(r["brief"], "h.r gets a reborrow of longest’s result.");
}

#[test]
fn a_closure_result_can_move_directly_to_a_parameter() {
    // _3 = Fn::call(move _4, move _5) returns to bb1.
    // _2 = whole(move _3, const true). The ABI argument tuple of
    // Fn::call must not be confused with the actual input to whole.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1595_struct_arm_parts_moved");
    let r = rows
        .iter()
        .find(|r| r["route"] == json!(["bb0[9]", "bb1[2]"]) && r["fact"]["kind"] == "Relay")
        .unwrap();
    assert_eq!(r["fact"]["mode"]["Direct"], "Move");
    assert_eq!(r["fact"]["passed"]["local"], 3);
    assert_eq!(r["fact"]["receiver"], "whole");
    assert_eq!(r["fact"]["argument"], 1);
    assert_eq!(r["brief"], "Move from mk’s result to p in whole.");
}

#[test]
fn distinguish_for_setup_from_the_reference_next_yields() {
    // _6 or _7 is the fresh iterator moved from IntoIterator's
    // result. Its next call in bb6 returns a Some payload on bb10,
    // copied into _14 (shared) or moved into _15 (mutable).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, setup, kind, source, iterator, mode) in [
        ("c8_04_vec_for_ref", "bb3[4]", "SharedRef", 9, 6, "shared"),
        ("c8_05_vec_for_mut", "bb3[5]", "MutRef", 10, 7, "mut"),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let yielded: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "Yielded")
            .collect();
        assert_eq!(yielded.len(), 1);
        let r = yielded[0];
        assert_eq!(r["role"], "arrow");
        assert_eq!(r["fact"]["setup"][0], setup);
        assert_eq!(r["fact"]["iterator"]["local"], iterator);
        assert_eq!(r["fact"]["dest"]["name"], "i");
        assert_eq!(r["fact"]["dest"]["ty"], kind);
        assert_eq!(r["fact"]["item"]["local"], source);
        assert_eq!(r["witness"], "Point(At(bb10[1]))");
        assert_eq!(
            r["route"],
            json!(["bb6[6]", "bb7[3]", "bb10[0]", "bb10[1]"])
        );
        assert_eq!(r["label"], "On each pass, ");
        assert!(rows.iter().any(|v| v["role"] == "dot"
            && v["fact"]["loan"]["issue"] == setup
            && v["fact"]["kind"] == "Borrow"
            && v["label"].is_null()
            && v["node"] != r["node"]));
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == mode));
    }
}

#[test]
fn iteration_tracks_the_deref_reborrow_and_selected_payload_separately() {
    // _8 = DerefMut(move _9), _7 = &mut (*_8), _6 = iter_mut(move _7).
    // IntoIterator consumes _6, and the synthetic _10 is assigned
    // before the loop. _18 = move ((_13 as Some).0: &mut i32).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_08_iter_mut");
    let input = rows.iter().find(|r| r["fact"]["kind"] == "Relay").unwrap();
    assert_eq!(input["role"], "call");
    assert_eq!(input["fact"]["mode"]["Reborrow"]["kind"], "Mutable");
    assert_eq!(input["fact"]["receiver"], "iter_mut");
    assert_eq!(
        input["route"],
        json!(["bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]"])
    );
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Yielded")
        .unwrap();
    assert_eq!(r["role"], "arrow");
    assert_eq!(
        r["fact"]["setup"],
        json!(["bb3[8]", "bb3[9]", "bb4[0]", "bb4[2]", "bb5[1]", "bb6[3]"])
    );
    assert_eq!(r["fact"]["item"]["local"], 13);
    assert_eq!(r["fact"]["dest"]["id"]["local"], 18);
    assert_eq!(
        r["route"],
        json!(["bb8[6]", "bb9[3]", "bb12[0]", "bb12[1]"])
    );
    for style in ["brief", "explain"] {
        assert!(r[style].as_str().unwrap().contains("mutable reference"));
        assert_eq!(r["element"],true);
        assert!(r[style].as_str().unwrap().contains(" of v.") ||
            r[style].as_str().unwrap().contains(" into v."));
    }
}

#[test]
fn returned_field_reference_keeps_both_borrow_sites() {
    // _2 = &'?3 ((*_1).0: T); _0 = &'?4 (*_2).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_02_generic_struct_method", true);
    let rows = side["records"].as_array().unwrap();
    let r = rows
        .iter()
        .find(|r| r["fact"]["usage"]["Return"]["region"] == 4)
        .unwrap();
    assert_eq!(r["fact"]["loan"]["source"]["name"], "self.x");
    assert_eq!(r["fact"]["loan"]["region"], 3);
    assert_eq!(r["fact"]["to"], "Return");
    assert_eq!(
        r["fact"]["usage"]["Return"]["via"],
        json!({"local":2,"projection":["deref"]})
    );
    assert_eq!(r["route"], json!(["bb0[1]", "bb0[2]"]));
    assert_eq!(r["fact"]["usage"]["Return"]["second"]["at"], "bb0[2]");
    assert_eq!(
        r["explain"],
        "This function takes an immutable reference to self.x and returns an immutable reborrow."
    );
    assert_eq!(
        r["brief"],
        "self.x is borrowed (immutable). The function returns an immutable reborrow."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "return"));
}

#[test]
fn loop_input_is_the_argument_to_into_iterator_and_precedes_every_item() {
    // _6 = &'?2 mut _1 followed by IntoIterator::into_iter(move _6).
    // This setup precedes the first test, including the empty case.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c8_05_vec_for_mut", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["usage"]["Loop"]["into"] == "bb3[6]")
        .unwrap();
    assert_eq!(r["role"], "dot");
    assert_eq!(r["fact"]["usage"]["Loop"]["passed"]["local"], 6);
    assert_eq!(r["route"], json!(["bb3[5]", "bb3[6]"]));
    assert!(r["arm"].is_null());
    assert_eq!(
        r["explain"],
        "Rust takes a mutable reference to v for this loop’s iterator (requires mut on v)."
    );
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["mode"] == "argument"));
}

#[test]
fn only_credit_the_return_on_its_own_selected_leg() {
    // longest: _0 = copy _1 at bb3[2], _0 = copy _2 at bb4[2].
    // These are separate deliveries, each before the common return.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c10_06_longest", true);
    for (local, place, read, leg) in [(1, "x", "bb3[2]", "bb3[0]"), (2, "y", "bb4[2]", "bb4[0]")] {
        let row = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| {
                o["mode"] == "return" && o["transport"]["proof"]["selected"]["local"] == local
            })
            .unwrap();
        let r = &side["records"][row["proof"].as_u64().unwrap() as usize];
        assert_eq!(r["fact"]["source"]["name"], place);
        assert_eq!(r["fact"]["to"], "Return");
        assert_eq!(r["route"], json!([read]));
        assert!(r["arm"].as_str().unwrap().ends_with(leg));
    }
}

#[test]
fn struct_field_dots_state_the_new_type_and_arrows_state_the_transfer() {
    // bb2[0] _1 = User { active: const true, username: move _2,
    // email: move _3, sign_in_count: const 1_u64 }.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_01_struct_field_read");
    for (index, field, string) in [
        (0, "active", false),
        (1, "username", true),
        (2, "email", true),
        (3, "sign_in_count", false),
    ] {
        let name = format!("user1.{field}");
        let dot = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["fact"]["dest"]["name"] == name)
            .unwrap();
        assert_eq!(dot["role"], "dot");
        assert_eq!(
            dot["fact"]["dest"]["id"],
            json!({"local":1,"projection":[{"field":index}]})
        );
        assert_eq!(
            dot["fact"]["origin"]["Member"],
            json!({"operand":index,"string":string,"copy_type":!string,"copied_from":null,"constant":!string})
        );
        if string {
            assert_eq!(
                dot["explain"],
                format!("{name} now owns a String moved from String::from’s result.")
            );
            let arrow = rows
                .iter()
                .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == name)
                .unwrap();
            assert_eq!(arrow["role"], "arrow");
            assert_eq!(arrow["fact"]["via"]["Staged"]["operand"], index);
            assert_eq!(arrow["fact"]["via"]["Staged"]["source"]["local"], index + 1);
            assert_eq!(arrow["delivery"], "bb2[0]");
            assert_eq!(
                arrow["brief"],
                format!("Move from String::from’s result to {name}.")
            );
        } else {
            assert_eq!(
                dot["explain"],
                format!("{name} now holds a {}.",if index==0 {"bool"} else {"u64"})
            );
        }
    }
    // A separate string goes into the sole field of Some.
    let (_, rows) = render(dir.path(), "c6_04_match_moves_string");
    let payload = rows
        .iter()
        .find(|r| r["fact"]["dest"]["components"][0]["Variant"]["arity"] == 1)
        .unwrap();
    assert_eq!(
        payload["brief"],
        "Move from String::from’s result to the String in opt."
    );
}

#[test]
fn nested_payloads_are_proved_by_projection_even_if_the_regions_differ() {
    // _23 = discriminant(_19), Some enters bb19. In bb20 the two
    // reads of (_19 as Some).0 have regions 21/22 and 24/25.
    // _24 copies the former pair's field 0, _25 the latter's field 1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "e2_if_let_split_once");
    for (i, name, read) in [(0, "key", "bb20[1]"), (1, "_value", "bb20[3]")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["dest"]["name"] == name && r["fact"]["callee"] == "split_once")
            .unwrap();
        let part = &r["fact"]["via"]["Payload"];
        assert_eq!(
            part["source"],
            json!({"local":19,"projection":[{"downcast":1},{"field":0},{"field":i}]})
        );
        assert_eq!(part["inner"], json!([i.to_string()]));
        assert_eq!(r["route"], json!(["bb17[2]", "bb18[3]", "bb19[0]", read]));
        assert_eq!(r["label"], "On each pass where matching Some, ");
        for style in ["explain", "brief"] {
            assert!(r[style]
                .as_str()
                .unwrap()
                .contains(if i==0 {"the first field of the payload"}else{"the second field of the payload"}));
        }
    }
}

#[test]
fn post_analysis_elaboration_finds_boxed_closures_and_skips_moved_guards() {
    // kept and local retain drop(_2) for g in normal MIR. In dropped,
    // _12 = move _2 before mem::drop. Its later NLL drop(_2) is gone
    // on the normal path, even though cleanup also mentions _2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "boxed_closure_borrow_1104");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "Drop")
        .collect();
    for at in ["bb3[4]", "bb6[8]"] {
        let g = drops
            .iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "g" && r["witness"] == format!("Point(At({at}))")
            })
            .unwrap();
        assert!(g["fact"]["block"].is_number());
        assert_eq!(g["fact"]["flag"], false);
        assert_eq!(g["brief"], "g goes out of scope. Resource dropped.");
    }
    assert!(!drops.iter().any(|r| r["fact"]["place"]["name"] == "h"));
}

#[test]
fn folded_refmut_drop_precedes_the_boundary_of_the_static_borrow() {
    // x05 _4 = RefCell::borrow_mut(move _5). c15 borrows _1, calls
    // Deref on _11, then _9 = &(*_10), _8 = RefCell::borrow_mut(move _9).
    // In both the exact drop survives elaboration and precedes its edge.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, name, issue, deref, call, n, at, next) in [
        (
            "x05_refcell_deref_assign",
            "c",
            "bb1[5]",
            None,
            "bb1[6]",
            4,
            "bb4[1]",
            "bb5[0]",
        ),
        (
            "c15_08_rc_refcell",
            "value",
            "bb3[9]",
            Some("bb3[10]"),
            "bb4[2]",
            8,
            "bb7[1]",
            "bb8[0]",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let obligation = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["role"] == "TempDrop")
            .unwrap();
        let r = &rows[obligation["proof"].as_u64().unwrap() as usize];
        let guard = &r["fact"]["guard"];
        assert_eq!(r["role"], "dot");
        assert_eq!(r["witness"], format!("Point(At({at}))"));
        assert_eq!(r["fact"]["place"]["id"]["local"], n);
        assert!(r["fact"]["block"].is_number());
        assert_eq!(guard["input"]["name"], name);
        assert_eq!(guard["issue"], issue);
        assert_eq!(guard["call"], call);
        assert_eq!(guard["deref"], json!(deref));
        assert_eq!(r["explain"], "Rust drops the temporary RefMut guard here.");
        let end = rows
            .iter()
            .find(|e| {
                    e["mark"].as_str().unwrap().starts_with(&format!("{name}@L"))
                    && e["fact"]["kind"] == "End"
                    && e["witness"] == format!("Edge({at}, {next})")
            })
            .unwrap();
        // The guard has its own real column now. Its pre-drop cut
        // precedes the lender's normal edge at exactly that drop.
        assert!(r["mark"].as_str().unwrap().starts_with("(temporary)@L"));
        assert_ne!(end["node"],r["node"]);
        assert_eq!(end["fact"]["loan"]["issue"],issue);
        assert!(end["explain"].as_str().unwrap().contains("RefMut guard"));
    }
}

#[test]
fn an_open_struct_drop_distinguishes_the_skipped_field_from_what_is_dropped() {
    // user2 = User { active: copy (_1.0), username: move (_1.1),
    // email: move _5 }. In normal ElaborateDrops the last drop(_1)
    // becomes drop((_1.2: String)). Only cleanup mentions drop(_1.1).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_04_struct_update", true);
    let records = side["records"].as_array().unwrap();
    let rows = side["obligations"].as_array().unwrap();
    let proof = |projection: &str| {
        let slot = format!("Drop@bb12[1]/_1{projection}");
        let row = rows
            .iter()
            .find(|r| r["stmt"].as_str().is_some_and(|s| s.ends_with(&slot)))
            .unwrap();
        &records[row["proof"].as_u64().unwrap() as usize]
    };
    let root = proof("");
    let email = proof(".2");
    assert_ne!(root["node"], email["node"]);
    assert_eq!(root["fact"]["parts"]["skipped"]["name"], "user1.username");
    assert_eq!(root["fact"]["parts"]["retained"], email["fact"]["place"]);
    assert_eq!(root["fact"]["block"], email["fact"]["block"]);
    assert_eq!(
        root["brief"],
        "user1.email dropped (user1.username moved out)."
    );
    assert_eq!(
        root["explain"],
        "user1.username was moved out, so only user1.email is dropped."
    );
    let end=records.iter().find(|r|r["node"]==root["node"] &&
        r["fact"]["kind"]=="StorageEnd" && r["fact"]["place"]==root["fact"]["place"]).unwrap();
    assert_eq!(end["witness"], "Point(At(bb13[0]))");
    assert!(end["id"].as_u64().unwrap() < root["id"].as_u64().unwrap());
    for style in ["explain","brief"] {
        assert_eq!(end[style], "user1 goes out of scope.");
    }
    assert_eq!(
        email["explain"],
        "The value in user1.email is dropped here."
    );
    assert!(!records
        .iter()
        .any(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == "user1.username"));
}

#[test]
fn unwinding_cleanup_is_always_qualified_and_separate_from_normal_destruction() {
    // bb6[0] = std::rt::panic_fmt(move _11) -> bb13. Both NLL and
    // ElaborateDrops keep bb13 (cleanup) drop(_1). bb11 drops _1
    // on a different path. This says nothing about whether a panic
    // occurs or which panic strategy an eventual binary will use.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "c9_06_panic_branch", true);
    assert!(!svg.contains("unwinds") && !svg.contains("during cleanup"));
    assert!(svg.contains("The other branch diverges"));
    let drops: Vec<_> = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .chain(side["internal"].as_array().unwrap().iter())
        .filter(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == "v")
        .collect();
    assert_eq!(drops.len(), 2);
    let r = drops
        .iter()
        .find(|d| d["witness"] == "Point(At(bb13[0]))")
        .unwrap();
    assert_eq!(r["rule"], "C6");
    assert!(side["records"].as_array().unwrap().iter().all(|x| x["witness"] != r["witness"]));
    assert_eq!(r["fact"]["cleanup"]["entry"], json!([13, 0]));
    assert_eq!(r["fact"]["exit"], json!([6, 0]));
    assert!(r["fact"]["cleanup"]["runtime_call"].is_number());
    assert_eq!(r["label"], "If the call unwinds, ");
    assert_eq!(
        r["explain"],
        "If the call unwinds, v is dropped during unwind cleanup."
    );
    assert_eq!(r["brief"], "If the call unwinds, v dropped during cleanup.");
    let normal = drops
        .iter()
        .find(|d| d["witness"] == "Point(At(bb11[8]))")
        .unwrap();
    assert!(normal["fact"]["cleanup"].is_null());
    assert!(normal["range"].is_array());
    assert_ne!(r["node"], normal["node"]);
    assert!(side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["stmt"]
            .as_str()
            .is_some_and(|s| s.ends_with("#Drop@bb13[0]~bb13[0]^bb6[0]/_1"))
            && o["c6"]["explicit_panic"] == true
            && o["proof"].is_null() && o["internal_cleanup"] == r["id"]));
}

#[test]
fn a_shared_cleanup_tail_keeps_each_normal_exit_and_its_own_arm() {
    // f: d selects bb4 (x.len() returns via bb5) or bb6 (_0 = 2).
    // Both normal continuations enter bb12 and drop(_6) then drop(_3).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "exit_branch_local_nested");
    for (at, exit, label) in [
        ("bb4[2]", json!([4, 2]), "When c is true and d is true, "),
        ("bb6[0]", json!([6, 0]), "When c is true and d is false, "),
    ] {
        for (name, point) in [("x", "bb12[1]"), ("t", "bb13[3]")] {
            let d = rows
                .iter()
                .find(|r| {
                    r["fact"]["kind"] == "Drop"
                        && r["fact"]["place"]["name"] == name
                        && r["fact"]["exit"] == exit
                })
                .unwrap();
            assert_eq!(d["label"], label);
            assert_eq!(d["departure"], at);
            assert_eq!(d["witness"], format!("Point(At({point}))"));
            if name == "x" && at == "bb4[2]" {
                let end = rows
                    .iter()
                    .find(|e| e["node"] == d["node"] && e["fact"]["kind"] == "End")
                    .unwrap();
                assert_eq!(end["witness"], "Edge(bb4[2], bb5[0])");
                assert!(end["id"].as_u64() < d["id"].as_u64());
            }
        }
    }
    // f_1525a: _0 = () on both returns. StorageDead(_5) before
    // drop(_2) and StorageDead(_1) after it also share the first dot.
    let (_, rows) = render(dir.path(), "borrow_ends_at_condition_exit_1525");
    for at in ["bb4[1]", "bb6[1]"] {
        assert!(rows.iter().any(|d| d["fact"]["place"]["name"] == "s"
            && d["departure"] == at
            && d["witness"] == "Point(At(bb11[2]))"
            && d["fact"]["kind"] == "Drop"));
    }
}

#[test]
fn nonreturning_loop_call_names_its_own_landing_pad() {
    // third: the no-return call has cleanup bb7 dropping t3 (_4)
    // then bb8 dropping s3 (_1). The pad numbers change in elaboration.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "panic_in_endless_loop_1545", true);
    assert!(!svg.contains("unwinds") && !svg.contains("during cleanup"));
    let rows = side["internal"].as_array().unwrap();
    for (name, at) in [("t3", "bb7[0]"), ("s3", "bb8[0]")] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Drop" && r["fact"]["place"]["name"] == name)
            .unwrap();
        assert_eq!(r["witness"], format!("Point(At({at}))"));
        assert_eq!(r["fact"]["exit"], json!([6, 9]));
        assert_eq!(r["fact"]["cleanup"]["entry"], json!([7, 0]));
        assert_eq!(r["rule"], "C6");
        assert_eq!(r["brief"], format!("If the call unwinds, {name} dropped during cleanup."));
    }
}

#[test]
fn assertion_path_postcondition_and_message_are_distinct() {
    // bb2[2] -> bb3 is the sole normal continuation. bb4 formats
    // the message and bb6[4] calls panic_fmt. Neither it nor the
    // failure reporter at bb9[18] reaches the move at bb8[10].
    let src = r#"fn main() {
    let s = String::from("abc");
    let r = &s;
    assert!(r.len() > 1, "too short: {}", s);
    assert_eq!(s.len(), 3);
    let t = s;
    println!("{}", t);
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "assert_message_then_move", src, true);
    let rows = side["records"].as_array().unwrap();
    for (kind, at, long, short) in [
        ("Move", "bb8[10]", "Move from s to t.", "Move from s to t."),
        ("Consumed", "bb8[10]", "s’s resource has moved to t. You can’t use s.", "s moved to t. Unusable."),
        ("Borrow", "bb3[9]", "len borrows s immutably.", "Immutable borrow of s for len."),
        ("Drop", "bb12[7]", "t goes out of scope. Its resource is dropped.", "t goes out of scope. Resource dropped."),
    ] {
        let row = rows.iter().find(|r| r["fact"]["kind"]==kind &&
            r["witness"]==format!("Point(At({at}))")).unwrap();
        assert_eq!(row["explain"],long);
        assert_eq!(row["brief"],short);
        assert!(row["cue"].to_string().contains("bb6[4]") && row["label"].is_null());
    }
    for key in ["explain", "brief"] {
        assert!(rows.iter().any(|r| r["mark"]=="s@L4:branch_line:full_privilege"
            && r[key]=="In the assertion, s owns its String."));
        assert!(rows.iter().any(|r| r["witness"]=="Point(At(bb4[5]))" &&
            r[key].as_str().unwrap().starts_with("If this assert! fails, panic! borrows s immutably")));
    }
    assert!(!svg.contains("other branch diverges") && !svg.contains("In the if branch"));
}

#[test]
fn assertion_path_survives_an_optional_check_and_an_enclosing_join() {
    // bb28 tests eq(incomplete, &b), with the operands negated by
    // assert!(!...). Failure enters bb29, which never returns. Both
    // paths around the earlier if-let reach this check on success.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_v2_reference_contents");
    let r = rows.iter().find(|r| r["body"]==14 && r["witness"]=="Point(At(bb30[22]))"
        && r["fact"]["kind"]=="Copy").unwrap();
    assert_eq!(r["arm"],"bb28[0] -> bb30[0]");
    assert_eq!(r["cue"]["AssertSuccess"]["failure"],"bb29[4]");
    assert_eq!(r["explain"], "Copy from the immutable reference in pair.left to copied.");
    assert_eq!(r["brief"], "Copy from pair.left to copied.");
}

#[test]
fn assertion_path_negated_operand_reverses_the_targets() {
    // On bb7 is_empty returning false selects bb9. The opposite edge
    // reaches core::panicking::panic at bb8[2], with cleanup only.
    let src = r#"fn main() {
    let v = vec![String::from("a")];
    let first = &v[0];
    assert!(!first.is_empty());
    let w = v;
    println!("{}", w.len());
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "negated_assertion", src, true);
    let r = side["records"].as_array().unwrap().iter().find(|x|x["mark"]=="v@L5:dot:move"
        && x["fact"]["kind"]=="Consumed").unwrap();
    assert_eq!(r["cue"]["AssertSuccess"]["failure"],"bb8[2]");
    assert_eq!(r["arm"], "bb7[0] -> bb9[0]");
    assert_eq!(r["explain"], "v’s resource has moved to w. You can’t use v.");
    assert_eq!(r["brief"], "v moved to w. Unusable.");
    assert!(!svg.contains("other branch diverges") && !svg.contains("On this path"));
}

#[test]
fn assertion_path_written_panic_keeps_its_condition_and_message_borrow() {
    // The n < 0 edge reaches an explicit panic; the message operand
    // is borrowed in bb1. Only unwind reaches bb5 from bb3[4].
    let src = r#"fn check(n: i32, msg: &String) {
    if n < 0 {
        panic!("negative: {}", msg);
    }
}
fn main() {
    let m = String::from("m");
    check(1, &m);
    let x = m;
    println!("{}", x);
}"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "panic_message", src, true);
    assert!(!svg.to_lowercase().contains("unwind"));
    for key in ["explain", "brief"] {
        assert!(side["records"].as_array().unwrap().iter().any(|r|
            r["mark"]=="msg@L3:call:pass_by_static_reference" &&
            r[key].as_str().unwrap().starts_with("When n < 0, panic! borrows msg immutably")));
    }
    for kind in ["End","CallerBoundary"] {
        assert!(side["internal"].as_array().unwrap().iter().any(|r| r["rule"]=="C6" &&
            r["witness"]=="Edge(bb3[4], bb5[0])" && r["fact"]["kind"]==kind));
    }
}

#[test]
fn fixed_point_samples_recurrent_read_and_exclusive_loan() {
    // counter = 0, AddWithOverflow(copy _1, ...), _1 = move (_4.0),
    // bb5 -> bb1. Neither the back edge nor the exit consumes _1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_04_loop_break_string");
    let r = rows
        .iter()
        .find(|r| r["fact"]["place"]["name"] == "counter" && r["fact"]["span"]["cyclic"] == true)
        .unwrap();
    assert_eq!(r["window"], "Throughout");
    assert_eq!(r["fact"]["access"], "SharedDuring");
    assert_eq!(r["fact"]["copy"], true);
    assert_eq!(r["brief"], "counter holds an i32.");
    // in_branch: _2 = &'?4 mut _1 at bb1[2]. Region 4 includes
    // bb2..=bb6 (back edge bb6 -> bb2) and bb7[0..=15].
    let (_, rows) = render(dir.path(), "loop_break_ref_lender");
    let inside = rows.iter().find(|r| r["mark"]=="b@L19-20:line:partial_privilege").unwrap();
    assert_eq!(inside["fact"]["access"], "SharedLoan");
    assert!(inside["fact"]["holder"].is_null());
    for style in ["explain", "brief"] {
        assert!(!inside[style].as_str().unwrap().contains("rb"));
    }
    let c = rows
        .iter()
        .find(|r| r["fact"]["place"]["name"] == "c" && r["fact"]["span"]["cyclic"] == true)
        .unwrap();
    assert_eq!(c["window"], "Throughout");
    assert_eq!(c["fact"]["access"], "ExclusiveLoan");
    assert_eq!(c["brief"], "c is mutably borrowed through rc. No direct use.");
    assert!(c["mark"].as_str().unwrap().contains("@L26-28:"));
    // The same MIR corridor also supplies the leg after the break
    // operand. Its text must not ascribe the loan to the old holder.
    let after=rows.iter().find(|x|x["fact"]["place"]["name"]=="c" &&
        x["mark"].as_str().unwrap().contains("@L30-31:")).unwrap();
    assert_eq!(after["brief"], "No direct access to c.");
    assert!(!after["explain"].as_str().unwrap().contains("through rc"));
    assert!(c["witness"]
        .as_str()
        .unwrap()
        .contains("AfterNormal(bb1[2]), to: [Before(bb7[7])]"));
}

#[test]
fn a_drawn_leg_requires_a_real_stop_before_the_competing_boundary() {
    // y (_3) is initialized before the outer loop. On bb2 -> bb3
    // the immutable borrow at bb3[3] does not prevent reading y. Going
    // around through bb9 and entering again is a different visit.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "basic_while");
    let y =
        rows.iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "y"
                    && r["witness"].as_str().unwrap().starts_with(
                        "DrawnSpan { from: OnEdge(bb2[4], bb3[0]), to: [Before(bb8[3])]",
                    )
            })
            .unwrap();
    assert_eq!(y["fact"]["span"]["filtered"], true);
    assert_eq!(y["fact"]["copy"], true);
    assert_eq!(y["brief"], "y holds an i32.");
    // two_breaks: _12 = move _2 at bb5[4]. This path and the
    // still-initialized bb8 path meet at bb10. No unconditional
    // permission on a stroke ending at that merge.
    let (_, rows) = render(dir.path(), "loop_break_after_move");
    assert!(!rows.iter().any(|r| r["fact"]["place"]["name"] == "w"
        && r["fact"]["access"] == "Read"
        && r["witness"]
            .as_str()
            .unwrap()
            .contains("to: [Before(bb10[0])]")));
}

#[test]
fn folded_alternatives_share_the_replacement_without_a_shared_source() {
    // assign_if: bb4[1] moves _2, bb6[1] moves _3. Both go through
    // bb8 to drop(_4) at bb9[3]. Normal successor bb10[0] writes
    // _4 = move _13. No transfer from either arm is unconditional.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "destructuring_assign_branches_1253");
    let drop = rows
        .iter()
        .find(|r| {
            r["fact"]["place"]["name"] == "x"
                && r["fact"]["replacement"] == "bb10[0]"
                && r["witness"] == "Point(At(bb9[3]))"
        })
        .unwrap();
    let group: Vec<_> = rows.iter().filter(|r| r["node"] == drop["node"]).collect();
    assert_eq!(group.len(), 4);
    assert_eq!(
        group[0]["explain"],
        "Rust drops the old value in x before replacing it."
    );
    assert_eq!(group[1]["witness"], "Point(At(bb10[0]))");
    assert_eq!(group[1]["fact"]["kind"], "Store");
    assert_eq!(group[1]["fact"]["dest"]["id"]["local"], 4);
    assert_eq!(group[2]["arm"], "bb3[8] -> bb4[0]");
    assert_eq!(group[3]["arm"], "bb3[8] -> bb6[0]");
    for r in &group[2..] {
        assert_eq!(r["fact"]["kind"], "Handoff");
        assert_eq!(r["witness"], "Point(At(bb10[0]))");
    }
    for r in &group[..2] {
        assert!(r["arm"].is_null());
        for at in ["bb4[1]", "bb6[1]"] {
            assert!(r["context"].as_str().unwrap().contains(at));
        }
    }
}

#[test]
fn moving_through_a_box_keeps_its_destructor_and_only_live_field_drops() {
    // bb6[3] drop(_1) elaborates to a pointee field drop through
    // _11 and <Box<P> as Drop>::drop on &mut _1. Field 0 moved.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "box_field_move");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["witness"] == "Point(At(bb6[3]))" && r["fact"]["kind"] == "Drop")
        .collect();
    assert_eq!(drops.len(), 2);
    let root = drops
        .iter()
        .find(|r| r["fact"]["decision"] == "BoxDestructor")
        .unwrap();
    assert_eq!(root["explain"], "Rust runs the Box destructor for b here.");
    let tag = drops
        .iter()
        .find(|r| r["fact"]["box_pointer"].is_number())
        .unwrap();
    assert_ne!(tag["node"], root["node"]);
    assert_eq!(
        tag["fact"]["place"]["id"],
        json!({"local":1,"projection":["deref",{"field":1}]})
    );
    assert_eq!(tag["explain"], "The value in b.tag is dropped here.");
    // Without the second String field there's just the Box drop.
    let (_, rows) = render(dir.path(), "box_field_move_all");
    let drops: Vec<_> = rows
        .iter()
        .filter(|r| r["witness"] == "Point(At(bb4[3]))" && r["fact"]["kind"] == "Drop")
        .collect();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0]["fact"]["decision"], "BoxDestructor");
}

#[test]
fn a_conditionally_moved_box_field_keeps_its_own_drop_flag() {
    // At bb9[2] the elaboration switches on _9. True drops
    // ((*_14).0), then both paths drop ((*_14).1) before Box::drop.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "box_field_move_branch");
    for (name, guarded) in [("b.name", true), ("b.tag", false), ("b", false)] {
        let r = rows
            .iter()
            .find(|r| {
                r["witness"] == "Point(At(bb9[2]))"
                    && r["fact"]["kind"] == "Drop"
                    && r["fact"]["place"]["name"] == name
            })
            .unwrap();
        assert_eq!(r["fact"]["flag"], guarded);
        assert_eq!(r["fact"]["decision"] == "BoxDestructor", name == "b");
    }
}

#[test]
fn replacement_through_a_pointer_requires_the_old_pointee_drop() {
    // str_ref: drop((*_1)) -> bb2, (*_1) = move _2. The owner of
    // the old String is the referent, never the reference itself.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "anonymous_deref");
    let r = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb2[0]" && r["witness"] == "Point(At(bb1[0]))")
        .unwrap();
    assert_eq!(
        r["explain"],
        "Rust drops the old value in *s before replacing it."
    );
    assert_eq!(
        r["fact"]["place"]["id"],
        json!({"local":1,"projection":["deref"]})
    );
    // drop((*_1)) -> bb4, (*_1) = move _4. The later assignment
    // (*_8) = move _14 has no drop after _11 = move ((*_8).0).
    let (_, rows) = render(dir.path(), "box_deref_write_1345");
    let b = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb4[0]" && r["witness"] == "Point(At(bb3[3]))")
        .unwrap();
    assert_eq!(
        b["explain"],
        "Rust drops the old value in *b before replacing it."
    );
    assert!(!rows
        .iter()
        .any(|r| r["witness"] == "Point(At(bb17[4]))" && r["fact"]["kind"] == "Drop"));
}

#[test]
fn a_nested_break_keeps_the_sibling_drop_on_its_own_dot() {
    // nested: _2 = move ((_4.0).0) at bb10[0]. At bb10[2]
    // drop(_4) keeps ((_4.0).1) and _4.1. The false arm drops _4.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "break_field_out_1280");
    let at =
        |r: &&Value| r["witness"] == "Point(At(bb10[2]))" && r["fact"]["exit"] == json!([10, 0]);
    let root = rows
        .iter()
        .filter(at)
        .find(|r| r["fact"]["place"]["name"] == "o")
        .unwrap();
    assert_eq!(root["fact"]["parts"]["skipped"]["name"], "o.inner.first");
    let tag = rows
        .iter()
        .filter(at)
        .find(|r| r["fact"]["place"]["name"] == "o.inner.tag")
        .unwrap();
    assert_eq!(root["fact"]["parts"]["retained"], tag["fact"]["place"]);
    assert_ne!(root["node"], tag["node"]);
    assert_eq!(
        tag["fact"]["place"]["id"],
        json!({"local":4,"projection":[{"field":0},{"field":1}]})
    );
    assert_eq!(
        tag["explain"],
        "When c is true, the value in o.inner.tag is dropped here."
    );
}

#[test]
fn an_open_drop_guard_does_not_guard_its_sibling() {
    // field: switchInt(copy _11) bypasses drop((_2.0)), then both
    // normal routes drop ((_2.1)). The parent has no direct drop.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "block_break_skips_move_1286");
    let find = |name: &str| {
        rows.iter()
            .find(|r| r["fact"]["place"]["name"] == name && r["witness"] == "Point(At(bb8[3]))")
            .unwrap()
    };
    let root = find("p");
    assert_eq!(
        root["brief"],
        "Rust drops p.name only if it still holds a value. Rust drops p.bio."
    );
    assert_eq!(
        root["fact"]["field_flag"],
        find("p.name")["fact"]["place"]["id"]
    );
    assert_ne!(root["node"], find("p.name")["node"]);
    assert_eq!(find("p.name")["fact"]["flag"], true);
    assert_eq!(find("p.bio")["fact"]["flag"], false);
}

#[test]
fn a_temporary_constructor_keeps_the_ignored_field_drop() {
    // ignore_second: bb2[3] moves _4.0 out of W2. bb2[4] drop(_4)
    // elaborates to drop((_4.1)) alone.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "ctor_let_950");
    let d = rows
        .iter()
        .find(|r| r["fact"]["temporary"] == true && r["witness"] == "Point(At(bb2[4]))")
        .unwrap();
    assert_eq!(
        d["fact"]["parts"]["skipped"]["id"],
        json!({"local":4,"projection":[{"field":0}]})
    );
    assert_eq!(
        d["fact"]["parts"]["retained"]["id"],
        json!({"local":4,"projection":[{"field":1}]})
    );
    assert_eq!(
        d["brief"],
        "Initialized fields dropped, skipping the first field of this temporary."
    );
}

#[test]
fn an_enum_payload_needs_a_variant_test_and_its_own_drop_flag() {
    // guarded_match: the first arm moves ((_1 as Some).0).
    // bb18[1] drop(_1) elaborates to _19 = discriminant(_1).
    // The Some route tests _17 before dropping ((_1 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_join_boundaries_1966");
    let ds: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["fact"]["kind"] == "Drop"
                && r["witness"] == "Point(At(bb18[1]))"
                && r["fact"]["variant"]["variant"] == "Some"
        })
        .collect();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0]["node"], ds[1]["node"]);
    assert!(ds[0]["order"][2].as_u64() < ds[1]["order"][2].as_u64());
    assert_eq!(
        ds[0]["explain"],
        "Rust checks the variant of input to decide what to drop."
    );
    assert_eq!(
        ds[1]["fact"]["place"]["id"],
        json!({"local":1,"projection":[{"downcast":1},{"field":0}]})
    );
    assert_eq!(ds[1]["fact"]["flag"], true);
    assert_eq!(
        ds[1]["brief"],
        "The String in input dropped only if its flag is set."
    );
}

#[test]
fn an_unnamed_owned_argument_still_has_a_drop() {
    // take(_1: String) has no debug binding and no read. Both
    // borrowck and elaborated MIR retain drop(_1) after _0 = ().
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "nested_sibling_exit_1876");
    let r = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Drop"
                && r["fact"]["place"]["name"] == "parameter 1"
                && r["witness"] == "Point(At(bb0[1]))"
        })
        .unwrap();
    assert!(r["fact"]["block"].is_number());
    assert_eq!(r["fact"]["place"]["id"], json!({"local":1,"projection":[]}));
    assert_eq!(r["explain"], "The value in parameter 1 is dropped here.");
}

#[test]
fn a_folded_operand_cannot_authorize_a_sibling_exit() {
    // same_row: bb1[3] transfers the operand to drop and returns to
    // bb2[0]. bb2[2] then leaves via bb4[1] drop(_2). The false
    // edge goes straight to bb3[0], never crossing the call.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "drop_exit_sites_1904");
    let d = rows
        .iter()
        .find(|r| {
            r["fact"]["place"]["name"] == "p"
                && r["witness"] == "Point(At(bb4[1]))"
                && r["fact"]["exit"] == json!([2, 2])
                && r["fact"]["field_flag"]["local"] == 2
        })
        .unwrap();
    assert!(rows.iter().any(|r| r["body"] == d["body"] && r["fact"]["place"]["name"]=="p.a"
        && r["fact"]["exit"]==json!([2,2]) && r["empty_drop"]==true
        && r["explain"].as_str().is_some_and(|s|s.contains("skips p.a"))));
    assert_eq!(d["label"], "When c is true, ");
    assert!(d["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb1[3], bb2[0])"));
    assert!(!rows.iter().any(|r| r["fact"]["exit"] == json!([3, 0])
        && r["body"] == d["body"]
        && r["context"]
            .as_str()
            .unwrap()
            .contains("OnEdge(bb1[3], bb2[0])")));
}

#[test]
fn nested_options_keep_a_runtime_field_witness_on_both_arms() {
    // parts: drop(_1) in bb1 and bb7 both keep drop((_1.1)) after
    // elaboration. Only the Some route moves out of ((_1.0 as Some).0).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "let_else_exit_drops_906");
    for (arm, witness) in [("None", "Point(At(bb1[1]))"), ("Some", "Point(At(bb7[1]))")] {
        let d = rows
            .iter()
            .find(|r| {
                r["fact"]["place"]["name"] == "p"
                    && r["witness"] == witness
                    && r["fact"]["decision"] == "Fields"
            })
            .unwrap();
        assert_eq!(d["label"], format!("When Rust matches {arm}, "));
        assert_eq!(
            d["fact"]["retained"],
            json!({"local":1,"projection":[{"field":1}]})
        );
        assert!(d["fact"]["block"].is_number());
    }
    // _4 = P { a: move _5, b: move _6 }. Even on the None path
    // this unnamed scrutinee retains a drop of (_4.1: String).
    let (_, rows) = render(dir.path(), "scrutinee_literal_temps_954");
    let t = rows
        .iter()
        .find(|r| r["fact"]["temporary"] == true && r["witness"] == "Point(At(bb11[0]))")
        .unwrap();
    assert_eq!(
        t["fact"]["retained"],
        json!({"local":4,"projection":[{"field":1}]})
    );
    assert!(t["fact"]["block"].is_number());
}

#[test]
fn the_last_direct_read_of_a_repointed_binding_needs_no_unique_origin() {
    // _2 initially borrows (*_1)[_3]. bb11[5] repoints it from _22.
    // bb8[7] reads it during the loop. bb9[7] _0 = &(*_2), followed
    // by StorageDead(_2), is a separate final direct read.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_01_largest_generic");
    let uses: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "LastUse" && r["fact"]["holder"]["name"] == "largest")
        .collect();
    assert_eq!(uses.len(), 1);
    let r = uses[0];
    assert_eq!(r["role"], "dot");
    assert_eq!(r["witness"], "Point(At(bb9[7]))");
    assert_eq!(r["fact"]["definition"], "current");
    assert_eq!(
        r["brief"],
        "Last direct use of largest."
    );
    assert!(rows.iter().any(|x| x["role"] == "arrow"
        && x["body"] == r["body"]
        && x["witness"] == r["witness"]
        && x["fact"]["kind"] == "Borrow"
        && x["fact"]["to"] == "Return"));
}

#[test]
fn two_reborrows_of_one_rc_keep_the_correct_consumers_and_arguments() {
    // _4 = &_1, _3 = &(*_4), Clone::clone(move _3). Then
    // _12 = &_1, _11 = &(*_12), Rc::strong_count(move _11).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_05_rc_strong_count");
    for (consumer, src, read, call, passed) in [
        ("Rc::clone", "bb1[4]", "bb1[5]", "bb1[6]", 3),
        ("Rc::strong_count", "bb2[11]", "bb2[12]", "bb2[13]", 11),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["loan"]["issue"] == src && r["fact"]["kind"] == "Borrow")
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["route"], json!([src, read, call]));
        assert_eq!(r["fact"]["usage"]["Argument"]["passed"]["local"], passed);
        assert_eq!(
            r["explain"],
            format!("Rust borrows a immutably, then reborrows it for {consumer}.")
        );
        assert_eq!(r["brief"],format!("Immutable borrow of a, then reborrow for {consumer}."));
        assert_eq!(r["fact"]["loan"]["source"]["name"], "a");
        assert_eq!(r["fact"]["loan"]["kind"], "Shared");
        assert_eq!(r["fact"]["usage"]["Argument"]["kind"], "Shared");
        assert!(!rows.iter().any(|x| x["role"] == "dot"
            && x["fact"]["loan"]["issue"] == src
            && x["fact"]["kind"] == "Borrow"));
    }
}

#[test]
fn refcell_guard_kinds_are_distinct_from_the_shared_input_loan() {
    // _10 = &_1, _9 = RefCell::borrow_mut(move _10). Later
    // _21 = &_1, _20 = RefCell::borrow(move _21). Both holders
    // expire on the normal edges out of the respective drops.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_07_refcell_borrow_mut");
    for (kind, call, local, drop, ret) in [
        ("RefMut", "bb4[9]", 9, "bb7[1]", "bb8[0]"),
        ("Ref", "bb8[15]", 20, "bb14[2]", "bb15[0]"),
    ] {
        let d = rows
            .iter()
            .find(|r| {
                r["fact"]["guard"]["call"] == call && r["witness"] == format!("Point(At({drop}))")
            })
            .unwrap();
        let end = rows
            .iter()
            .find(|r| {
                r["fact"]["guard_end"]["local"]["local"] == local
                    && r["witness"] == format!("Edge({drop}, {ret})")
            })
            .unwrap();
        assert_ne!(d["node"], end["node"]);
        assert_eq!(end["fact"]["guard_end"]["block"], d["fact"]["block"]);
        assert_eq!(end["fact"]["loan"]["kind"], "Shared");
        assert_eq!(d["brief"], format!("The {kind} guard is dropped."));
        assert_eq!(
            end["brief"],
            format!("The immutable borrow of c ends at the {kind} drop.")
        );
    }
}

#[test]
fn two_slices_name_their_distinct_recipients_at_index() {
    // bb1[7] _3 = index(move _4, move _5), _2 = &(*_3).
    // bb2[10] _7 = index(move _8, move _9), _6 = &(*_7).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_08_string_slices");
    for (issue, call, store, dest, name) in [
        ("bb1[4]", "bb1[7]", "bb2[2]", 2, "hello"),
        ("bb2[7]", "bb2[10]", "bb3[2]", 6, "world"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["route"], json!([issue, call]));
        let index = &r["fact"]["usage"]["Index"];
        assert_eq!(index["recipient"]["id"]["local"], dest);
        assert_eq!(index["selection"]["store"], store);
        let range = if name == "hello" { "0..5" } else { "6..11" };
        assert_eq!(
            r["explain"],
            format!("Rust borrows s immutably for s[{range}] to supply {name}.")
        );
        assert_eq!(
            r["brief"],
            format!("Immutable borrow of s for s[{range}] to supply {name}.")
        );
    }
}

#[test]
fn a_slice_passed_through_two_reborrows_reaches_first_word() {
    // _6 = &_1, _5 = index(move _6, move _7),
    // _4 = &(*_5), _3 = &(*_4), _2 = first_word(move _3).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_09_first_word_str");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Relay" && r["fact"]["receiver"] == "first_word")
        .unwrap();
    assert_eq!(r["role"], "call");
    assert_eq!(
        r["route"],
        json!(["bb1[6]", "bb1[9]", "bb2[2]", "bb2[3]", "bb2[4]"])
    );
    assert_eq!(r["witness"], "Edge(bb1[9], bb2[0])");
    assert_eq!(r["fact"]["passed"]["local"], 3);
    assert_eq!(r["fact"]["mode"]["Reborrow"]["kind"], "Shared");
    assert_eq!(
        r["brief"],
        "Immutable reborrow of my_string[..] for s in first_word."
    );
}

#[test]
fn a_chained_receiver_only_names_the_input_that_went_to_parameter_one() {
    // shoes_in_size: _4 = into_iter(move _5), filter(move _4, move _6).
    // get(move _9, move _10) passes _8 to copied. Option<&i32> is Copy
    // despite the use of MIR Move. entry(move _18, move _19) returns
    // a non-Copy Entry in _17, then or_insert(move _17, const 0_i32).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, callee, source, local, how, consumer, edge) in [
        (
            "c13_07_into_iter_filter",
            "into_iter",
            "shoes",
            4,
            "Move",
            "filter",
            "Edge(bb0[4], bb1[0])",
        ),
        (
            "c8_12_hashmap_insert_get",
            "get",
            "scores",
            8,
            "ByValue",
            "copied",
            "Edge(bb4[10], bb5[0])",
        ),
        (
            "c8_14_hashmap_entry",
            "entry",
            "map",
            17,
            "Move",
            "or_insert",
            "Edge(bb9[8], bb11[0])",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let rs: Vec<_> = rows
            .iter()
            .filter(|r| r["fact"]["kind"] == "Relay" && r["fact"]["callee"] == callee)
            .collect();
        assert_eq!(rs.len(), 1);
        let r = rs[0];
        assert_eq!(r["witness"], edge);
        assert_eq!(r["fact"]["passed"]["local"], local);
        assert_eq!(r["fact"]["mode"]["Method"]["how"], how);
        assert_eq!(r["fact"]["mode"]["Method"]["source"]["name"], source);
        assert_eq!(r["fact"]["receiver"], consumer);
        assert_eq!(r["fact"]["argument"], 1);
        let text = r["explain"].as_str().unwrap();
        if how == "Move" {
            assert!(text.contains(&format!(
                "{consumer} takes ownership of {callee}’s result for {source}."
            )), "{text}");
        } else {
            assert_eq!(r["phrase"], "MethodResult");
            assert_eq!(text, format!("{callee}’s result goes to {consumer}."));
            assert_eq!(r["brief"], text);
            assert!(rows.iter().any(|q| q["node"]==r["node"] && q["body"]==r["body"] &&
                q["route"]==json!(["bb4[5]","bb4[10]"]) &&
                q["fact"]["loan"]["source"]==r["fact"]["mode"]["Method"]["source"] &&
                q["explain"]==format!("{callee} borrows {source} immutably.")));
            assert!(!text.contains("takes ownership"));
        }
    }
}

#[test]
fn a_collective_constant_claim_requires_every_aggregate_operand() {
    // bb0[1]: _1 = [const 1_i32, ..., const 5_i32] and
    // _1 = IpAddr::V4(const 127_u8, const 0_u8, const 0_u8, const 1_u8).
    let dir = tempfile::tempdir().unwrap();
    for (fixture, place, n, product) in [
        ("c4_11_array_slice", "a", 5, "an array"),
        ("c6_01_enum_data", "home", 4, "the V4 variant"),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["fact"]["dest"]["name"] == place)
            .unwrap();
        assert_eq!(r["witness"], "Point(At(bb0[1]))");
        assert_eq!(r["fact"]["origin"]["Aggregate"]["arity"], n);
        assert_eq!(r["fact"]["origin"]["Aggregate"]["constants"], true);
        assert_eq!(
            r["brief"],
            format!("{place} holds {product} ({n} {}).", if place=="a" {"elements"}else{"fields"})
        );
        let hits: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
            .collect();
        assert_eq!(hits.len(), n);
        for i in 0..n {
            let o = hits.iter().find(|o| o["operand_member"] == i).unwrap();
            let p = &o["transport"]["proof"];
            assert_eq!(p["operand"], i);
            assert_eq!(p["read"], "bb0[1]");
            assert!(p["source"].is_null());
        }
    }
    // List::Cons(const 1_i32, move _2) has only one constant.
    let (_, side) = render_with_census(dir.path(), "c15_02_cons_list", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["witness"] == "Point(At(bb3[1]))")
        .unwrap();
    assert_eq!(r["fact"]["origin"]["Aggregate"]["constants"], false);
    assert_eq!(
        r["explain"],
        "list now holds the Cons variant with 2 fields."
    );
    assert!(!side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["role"] == "Transport" && o["proof"] == r["id"]));
}

#[test]
fn the_closure_and_its_counter_are_built_by_distinct_assignments() {
    // _1 = const 0_i32. _2 = {closure@...} { count: move _3 }
    // captures the reference in _3, not a copy of the counter.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_03_fnmut_counter");
    for (cut, text, origin) in [
        ("bb0[1]", "count holds an i32.", "Scalar"),
        ("bb0[6]", "inc holds a closure.", "Closure"),
    ] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Store" && r["witness"] == format!("Point(At({cut}))"))
            .unwrap();
        assert_eq!(r["brief"], text);
        assert_eq!(r["fact"]["origin"], origin);
    }
}

#[test]
fn constant_member_and_copied_member_are_different_events() {
    // _1 = User { active: const true, ... }, then
    // _4 = User { active: copy (_1.0: bool), ... }.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_04_struct_update", true);
    for (root, constant) in [(1, true), (4, false)] {
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Store"
                    && r["fact"]["dest"]["id"] == json!({"local":root,"projection":[{"field":0}]})
            })
            .unwrap();
        assert_eq!(r["fact"]["origin"]["Member"]["constant"], constant);
        assert_eq!(r["brief"],if constant {"user1.active holds a bool."} else {"user2.active gets a copy of user1.active."});
        let n = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
            .count();
        assert_eq!(n, 1);
        if !constant {
            assert_eq!(
                r["fact"]["stored"]["source"]["Binding"]["name"],
                "user1.active"
            );
            assert_eq!(r["fact"]["stored"]["operand"], 0);
            assert!(r["brief"]
                .as_str()
                .unwrap()
                .contains("a copy of user1.active"));
        }
    }
}

#[test]
fn nested_results_distinguish_the_drawn_call_from_its_own_input() {
    // _2 = add(1, 2) -> bb1, _1 = add(move _2, 3) -> bb2.
    // _2 = shout(move _3) -> bb2, _1 = shout(move _2) -> bb3.
    // _5 = map(move _6, move _10) -> bb6, _4 = collect(move _5) -> bb7.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, source, name, inner, outer, slot, how, words) in [
        (
            "x13_nested_same_fn_call",
            "add",
            "x",
            "bb0[2]",
            "bb1[0]",
            2,
            "ByValue",
            "another add result passed to a in add",
        ),
        (
            "x14_nested_string_fn",
            "shout",
            "s",
            "bb1[0]",
            "bb2[1]",
            2,
            "Move",
            "another shout result moved into s in shout",
        ),
        (
            "c13_06_iter_map_collect",
            "map",
            "v2",
            "bb5[3]",
            "bb6[2]",
            5,
            "Move",
            "map’s result moved into collect",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["kind"] == "Result" && r["fact"]["dest"]["name"] == name)
            .unwrap();
        assert!(r["witness"]
            .as_str()
            .unwrap()
            .starts_with(&format!("Edge({outer},")));
        let input = &r["fact"]["via"]["WithInputs"];
        assert_eq!(input["producer"], source);
        assert_eq!(input["first"]["call"], inner);
        assert_eq!(input["first"]["temporary"]["local"], slot);
        assert_eq!(input["how"], how);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with(&format!("{words}.")));
        let hits: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Result" && o["proof"] == r["id"])
            .collect();
        assert_eq!(hits.len(), 2);
        for (member, at) in [outer, inner].iter().enumerate() {
            let o = hits.iter().find(|o| o["member"] == member).unwrap();
            assert!(o["stmt"].as_str().unwrap().contains(&format!("@{at}~")));
        }
    }
}

#[test]
fn two_unnamed_argument_temporaries_have_separate_result_edges() {
    // bb0[2] _2 = String::from, bb1[1] _3 = String::from,
    // bb2[0] _1 = build_user(move _2, move _3).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_03_build_user_shorthand", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["callee"] == "build_user")
        .unwrap();
    let inputs = &r["fact"]["via"]["WithInputs"];
    for (key, slot, local, call) in [("first", 1, 2, "bb0[2]"), ("second", 2, 3, "bb1[1]")] {
        assert_eq!(inputs[key]["argument"], slot);
        assert_eq!(inputs[key]["temporary"]["local"], local);
        assert_eq!(inputs[key]["call"], call);
    }
    assert_eq!(r["witness"], "Edge(bb2[0], bb3[0])");
    assert_eq!(r["explain"],"u receives build_user’s return value, with separate String::from results moved into parameters 1 and 2.");
    assert_eq!(
        side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["role"] == "Result" && o["proof"] == r["id"])
            .count(),
        3
    );
}

#[test]
fn only_a_proved_vec_list_can_name_all_constant_inputs() {
    // bb1[0] (*_3).1.0.0 = [five i32 constants], _2 = move _3.
    // bb2[1] _1 = box_assume_init_into_vec_unsafe(move _2) -> bb3.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c8_07_vec_index_copy", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["origin"]["Vector"].is_object())
        .unwrap();
    let list = &r["fact"]["origin"]["Vector"]["list"];
    assert_eq!(r["route"], json!(["bb1[0]", "bb1[1]", "bb2[1]"]));
    assert_eq!(
        list["array"],
        json!({"local":3,"projection":["deref",{"field":1},{"field":0},{"field":0}]})
    );
    assert_eq!(list["boxed"], json!({"local":2,"projection":[]}));
    assert_eq!(list["arity"], 5);
    assert_eq!(
        r["explain"],
        "v now owns the new Vec and its 5 elements."
    );
    let rows = side["obligations"].as_array().unwrap();
    for i in 0..5 {
        let o = rows
            .iter()
            .find(|o| o["role"] == "Transport" && o["proof"] == r["id"] && o["operand_member"] == i)
            .unwrap();
        let input = &o["transport"]["proof"];
        assert_eq!(input["read"], "bb1[0]");
        assert_eq!(input["final_at"], "bb2[1]");
        assert_eq!(input["destination_component"], json!([{"Array":i}]));
    }
    // empty: bb0[3] std::vec::from_elem(move _3, const 0_usize)
    // uses one non-Copy operand and a count. It has no array write.
    let (_, rs) = render(dir.path(), "move_evaluation_review");
    let repeat = rs
        .iter()
        .find(|r| {
            r["fact"]["origin"]["Vector"].is_object()
                && r["witness"] == "Point(AfterNormal(bb0[3]))"
        })
        .unwrap();
    assert!(repeat["fact"]["origin"]["Vector"]["list"].is_null());
    assert!(!repeat["brief"].as_str().unwrap().contains("constant"));
}

#[test]
fn the_common_question_dot_can_contrast_both_checked_outcomes() {
    // At the direct parameter read issue '?3 (closure '?4), retained
    // through bb6[2] after taking Continue. It ends between bb7[1]
    // and bb7[2] on the Break leg. bb5's other edge is imaginary.
    let dir = tempfile::tempdir().unwrap();
    for (file, parameter, region, slot) in [
        ("c9_04_question_option", 1, 3, 1),
        ("shapes/v13_s42_question_closure_option", 2, 4, 3),
    ] {
        let (_, side) = render_with_census(dir.path(), file, true);
        let rs = side["records"].as_array().unwrap();
        let fork: Vec<_> = rs
            .iter()
            .filter(|r| r["fact"]["boundary"]["ThroughTry"].is_object())
            .collect();
        assert_eq!(fork.len(), 1);
        let r = fork[0];
        let d = &r["fact"]["boundary"]["ThroughTry"];
        assert_eq!(
            d["reborrow"]["source"]["id"],
            json!({"local":parameter,"projection":["deref"]})
        );
        assert_eq!(d["reborrow"]["region"], region);
        assert_eq!(d["slot"], slot);
        assert_eq!(d["split"], "bb3[3]");
        assert_eq!(d["continued"], "bb6[2]");
        assert_eq!(d["end"], "bb7[1]");
        assert_eq!(d["after"], "bb7[2]");
        assert_eq!(r["witness"], "Edge(bb0[6], bb0[7])");
        assert!(r["arm"].is_null());
        assert!(rs
            .iter()
            .all(|s| s["node"] != r["node"] || s["fact"]["kind"] != "End"));
        assert_eq!(rs.iter().filter(|s|s["node"]==r["node"] &&
            s["explain"].as_str().unwrap().contains("last direct use")).count(),1);
        assert!(rs.iter().any(|s|s["node"]==r["node"] && s["brief"]=="Last direct use of v." &&
            s["witness"]=="Point(At(bb0[6]))"));
        if parameter==1{
            assert_eq!(d["carrier"][0]["name"],"x");
            assert_eq!(r["brief"],"Reborrow ends on ? failure or continues through x until L3.");
            assert!(r["explain"].as_str().unwrap().contains("If ? succeeds, it continues through x until L3."));
        }else{
            assert_eq!(r["brief"],"Reborrow ends on ? failure and continues on success.");
        }
        let residual: Vec<_> = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| {
                (o["role"] == "BorrowEnd" || o["role"] == "CallerBoundary")
                    && o["proof"] == r["id"]
                    && o["stmt"].as_str().unwrap().contains("bb7[1]~bb7[2]")
            })
            .collect();
        assert_eq!(residual.len(), 2);
        assert!(residual.iter().any(|o| o["role"] == "CallerBoundary"
            && o["member"] == 1
            && o["stmt"].as_str().unwrap().ends_with(":caller")));
        assert!(residual.iter().any(|o| o["member"] == 2
            && o["stmt"]
                .as_str()
                .unwrap()
                .ends_with(&format!("/loan{slot}"))));
    }
}

#[test]
fn a_two_phase_activation_can_distinguish_two_constant_operands() {
    // _3 = &mut _1, Vec::push(move _3, const 5_i32). Later
    // _5 = &mut _1, Vec::push(move _5, const 6_i32).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_01_vec_new_push");
    for (issue, at, by, number) in [("bb1[3]", "bb1[4]", 3, 5), ("bb2[4]", "bb2[5]", 5, 6)] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "Activate" && r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert!(r["witness"]
            .as_str()
            .unwrap()
            .starts_with(&format!("Edge({at},")));
        assert_eq!(
            r["fact"]["method"],
            json!({"method":"push","constant":number,"receiver":{"local":by,"projection":[]}})
        );
        assert_eq!(r["phrase"]["Action"]["ending"],true);
        assert!(rows.iter().any(|x|x["node"]==r["node"] && x["fact"]["loan"]==r["fact"]["loan"]
            && x["explain"]==format!("push({number}) borrows v")));
        assert_eq!(r["explain"],"mutably (requires mut on v)");
        assert_eq!(r["brief"],format!("for push({number}) (requires mut on v)"));
    }
    // push(move _4, move _5) takes a String through a second local.
    let (_, rows) = render(dir.path(), "c8_06_vec_push_string");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Activate")
        .unwrap();
    assert!(r["fact"]["method"]["constant"].is_null());
    assert_eq!(r["brief"], "for push (requires mut on v)");
    assert_eq!(r["phrase"]["Action"]["ending"],true);
}

#[test]
fn a_reassignment_after_a_move_has_no_old_string_to_destroy() {
    // _3 = move _1 at bb1[3], followed by takes(move _3).
    // Drop elaboration removes bb3[0]'s drop(_1). The next
    // initialized value of _1 comes from _4 at bb4[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_12_move_then_reassign");
    let arrow = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["delivery"] == "bb4[0]")
        .unwrap();
    assert_eq!(
        arrow["fact"]["via"]["Staged"]["assignment"]["Restored"]["moved"],
        "bb1[3]"
    );
    assert_eq!(
        arrow["brief"],
        "s is initialized again with a move from String::from’s result."
    );
    let dot = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["delivery"] == "bb4[0]")
        .unwrap();
    assert_eq!(
        dot["explain"],
        "s owns a String from String::from again after the move (requires mut on s). This write runs no destructor for s."
    );
    assert!(!rows.iter().any(|r| r["body"] == dot["body"]
        && r["witness"] == "Point(At(bb3[0]))"
        && r["fact"]["kind"] == "Drop"));
}

#[test]
fn replacing_a_field_requires_its_elaborated_destructor() {
    // drop((_1.1: String)) -> bb6 survives. The next write
    // (_1.1: String) = move _4 replaces that field alone.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_02_struct_field_assign");
    let case = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Result" && r["delivery"] == "bb6[0]")
        .unwrap();
    let proof = &case["fact"]["via"]["Staged"]["assignment"]["Replaced"];
    assert_eq!(proof["drop"], "bb5[0]");
    assert_eq!(
        case["explain"],
        "The replacement String returned by String::from moves to user1.email."
    );
    let drop = rows
        .iter()
        .find(|r| r["fact"]["replacement"] == "bb6[0]")
        .unwrap();
    assert_eq!(drop["fact"]["block"], proof["block"]);
    let dot = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Store" && r["delivery"] == "bb6[0]")
        .unwrap();
    assert_eq!(
        dot["fact"]["origin"]["StringAgain"]["assignment"]["Replaced"],
        *proof
    );
    assert_eq!(dot["node"], drop["node"]);
    assert_eq!(dot["brief"], "user1.email gets the replacement String from String::from (moved, requires mut on user1).");
}

#[test]
fn folded_stores_keep_every_retained_intervening_drop_in_order() {
    // #1620 drops _1 before each overwrite, at bb2[0] and bb6[0].
    // #1645 moves _1 to drop first. Only bb7[0] drops a prior
    // String during reassignment. The first replacement slot is empty.
    let dir = tempfile::tempdir().unwrap();
    for (file, witnesses) in [
        (
            "known_bugs/1620_one_line_reassigns",
            vec![
                "Point(AfterNormal(bb0[1]))",
                "Point(At(bb2[0]))",
                "Point(At(bb3[0]))",
                "Point(At(bb6[0]))",
                "Point(At(bb7[0]))",
            ],
        ),
        (
            "known_bugs/1645_move_then_two_reassigns",
            vec![
                "Point(At(bb4[0]))",
                "Point(At(bb7[0]))",
                "Point(At(bb8[0]))",
            ],
        ),
    ] {
        let (_, rows) = render(dir.path(), file);
        let g: Vec<_> = rows
            .iter()
            .filter(|r| r["mark"].as_str().unwrap().starts_with("s@L7:dot:"))
            .collect();
        let types=g.iter().filter(|r|r["fact"]["kind"]=="CopyBehavior").collect::<Vec<_>>();
        assert!(types.len()<=1);
        for r in types{assert_eq!(r["fact"]["copy"],false);assert_eq!(r["fact"]["subject"]["name"],"s")}
        let g=g.into_iter().filter(|r|r["fact"]["kind"]!="CopyBehavior").collect::<Vec<_>>();
        let extra = usize::from(file.contains("1645"));
        assert_eq!(g.len(), witnesses.len()+extra);
        if extra == 1 {
            let moved = g.first().unwrap();
            assert_eq!(moved["assignment_order"],0);
            assert_eq!(moved["fact"]["kind"],"Consumed");
            assert_eq!(moved["witness"],"Point(At(bb1[3]))");
        }
        let g=&g[extra..];
        for (i, (row, witness)) in g.iter().zip(witnesses).enumerate() {
            assert_eq!(row["node"], g[0]["node"]);
            assert_eq!(row["witness"], witness);
            assert_eq!(
                row["fact"]["kind"],
                if i % 2 == 0 { "Store" } else { "Drop" }
            );
            if i % 2 == 1 {
                assert_eq!(row["fact"]["flag"], false);
                assert_eq!(row["fact"]["replacement"], g[i + 1]["delivery"]);
            }
        }
    }
}

#[test]
fn a_method_on_either_arm_requires_both_reservations_and_returns() {
    // switchInt(move _5) goes to bb7 or bb4. The two borrows
    // of _1 are bw46 and bw1. push uses _14, push_str uses _9.
    // bb4[7] reborrows *_3 only on the latter path.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "shapes/cr_p27_big15", true);
    let group = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["both"]["split"] == "bb3[2]")
        .collect::<Vec<_>>();
    assert_eq!(group.len(), 3);
    assert_eq!(group[0]["label"], "In either arm, ");
    assert_eq!(
        group[0]["witness"],
        "Union([Point(At(bb7[3])), Point(At(bb4[3]))])"
    );
    assert_eq!(
        group[1]["explain"],
        "Either push or push_str borrows acc mutably."
    );
    assert_eq!(
        group[2]["brief"],
        "Mutable borrow of acc ends on method return."
    );
    assert_eq!(
        group[2]["witness"],
        "Union([Edge(bb7[4], bb8[0]), Edge(bb5[2], bb6[0])])"
    );
    for (r, kind) in group.iter().zip(["Reserve", "Activate", "End"]) {
        assert_eq!(r["node"], group[0]["node"]);
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["fact"]["loan"]["index"], 46);
        assert_eq!(r["both"]["second"]["index"], 1);
    }
    let obligations = side["obligations"].as_array().unwrap();
    for (id, first, second) in [
        (
            &group[0]["id"],
            "Borrow@bb7[3]/loan46",
            "Borrow@bb4[3]/loan1",
        ),
        (
            &group[2]["id"],
            "BorrowEnd@bb7[4]~bb8[0]/loan46",
            "BorrowEnd@bb5[2]~bb6[0]/loan1",
        ),
    ] {
        let rows = obligations
            .iter()
            .filter(|o| &o["proof"] == id)
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        for (i, name) in [first, second].iter().enumerate() {
            assert!(rows
                .iter()
                .any(|o| o["member"] == i && o["stmt"] == format!("3#{name}")));
        }
    }
}

#[test]
fn guard_input_keeps_its_outer_arm_and_each_exit_has_its_own_cut() {
    // '?4 = {bb8[1..=7], bb9[0..=2], bb10[0..=3]}. The move out
    // of (_1 as Some).0 is bb10[5]. The other successor is bb11.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "crfix2_guard_payload_len");
    let group = rows
        .iter()
        .filter(|r| r["approach"] == "bb9[2] -> bb10[0]")
        .collect::<Vec<_>>();
    // Separate sibling scopes establish which s receives the
    // payload. The move belongs on o -> s, once, under the same
    // guard. The source states the two cuts and the resulting restriction.
    assert_eq!(group.len(), 3);
    assert_eq!(group[2]["witness"],"Point(At(bb10[5]))");
    assert_eq!(group[2]["role"],"dot");
    assert_eq!(group[2]["fact"]["kind"],"PartTaken");
    assert_eq!(group[2]["label"],"When matching Some and s.len() > 3, ");
    assert!(group[2]["explain"].as_str().unwrap().contains("can’t use o as a whole"));
    let moves = rows
        .iter()
        .filter(|r| r["witness"] == "Point(At(bb10[5]))" && r["fact"]["kind"] == "Move")
        .collect::<Vec<_>>();
    assert_eq!(moves.len(), 1);
    let movement = moves[0];
    assert_eq!(movement["role"], "arrow");
    assert_eq!(movement["arm"], "bb9[2] -> bb10[0]");
    assert!(movement["mark"].as_str().unwrap().starts_with("o>s@"));
    for style in ["explain", "brief"] {
        assert!(
            movement[style]
                .as_str()
                .unwrap()
                .contains("String in o to s")
                || movement[style]
                    .as_str()
                    .unwrap()
                    .contains("String in o moves to s")
        );
    }
    assert_eq!(
        movement["label"],
        "When matching Some and s.len() > 3, "
    );
    assert_eq!(group[0]["witness"], "Point(At(bb8[1]))");
    assert_eq!(group[0]["label"], "In the Some arm, ");
    assert_eq!(group[1]["witness"], "Edge(bb10[3], bb10[4])");
    for (i, k) in ["Borrow", "End"].iter().enumerate() {
        assert_eq!(group[i]["fact"]["kind"], *k);
        assert_eq!(group[i]["node"], group[0]["node"]);
        for style in ["explain", "brief"] {
            assert!(group[i][style]
                .as_str()
                .unwrap()
                .contains("String in o"));
        }
        if i > 0 {
            assert_eq!(
                group[i]["label"],
                "When matching Some and s.len() > 3, "
            );
        }
    }
    let other = rows
        .iter()
        .find(|r| r["fact"]["loan"]["region"] == 4 && r["arm"] == "bb9[2] -> bb11[0]")
        .unwrap();
    assert_ne!(other["node"], group[0]["node"]);
    assert_eq!(other["witness"], "Edge(bb9[2], bb11[0])");
    assert_eq!(
        other["label"],
        "When matching Some and (s.len() > 3) is false, "
    );
}

#[test]
fn only_the_comparison_result_survives_storage_dead() {
    // bb6[1] _8 = Gt(move _10, const 3_usize), StorageDead(_10),
    // switchInt(move _8) -> [0: bb8, otherwise: bb7].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "fubatch2_guard_copies_ref_1068");
    let start = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb7[6]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(start["arm"], "bb6[3] -> bb7[0]");
    assert_eq!(
        start["label"],
        "When matching Some and r.len() > 3, "
    );
    assert_eq!(
        start["cue"]["All"][1][2]["Comparison"]["definition"],
        "bb6[1]"
    );
    assert!(start["cue"]["All"][1][2]["Comparison"]["condition"].is_null());
}

#[test]
fn a_split_without_its_own_lane_needs_both_states() {
    // mut_ref, _5 = &'?6 mut _1. At bb2[14] the discriminant
    // branches to bb5 for None or bb4 for Some. '?6 contains
    // bb4[0] but excludes bb5[0]. Its later points at bb5[3..=4]
    // do not establish an uninterrupted loan through bb5[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_binding_value_1327");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "s3@L25:dot:mutable_reacquire")
        .unwrap();
    assert_eq!(r["fact"]["loan"]["region"], 6);
    assert_eq!(r["witness"], "Edge(bb2[14], bb5[0])");
    assert_eq!(r["contrast"]["other"], "bb4[0]");
    assert_eq!(r["contrast"]["ended"]["Enum"]["value"], "0");
    assert_eq!(r["contrast"]["continues"]["Enum"]["value"], "1");
    assert!(r["arm"].is_null());
    assert_eq!(
        r["explain"],
        "The mutable borrow of s3 ends for None and continues for Some."
    );
    assert_eq!(
        r["brief"],
        "The mutable borrow of s3 ends for None and continues for Some."
    );
}

#[test]
fn one_arm_can_have_the_only_direct_read_of_a_reference_parameter() {
    // run, bb4[4] switches on a copy of _2 (c). bb5 doesn't
    // read _1. bb6[4] is _11 = &'?13 (*_1), its first direct use.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "param_pushed_into_vec_in_arm_1512");
    let r = rows
        .iter()
        .find(|r| r["body"] == 3 && r["witness"] == "Edge(bb4[4], bb5[0])")
        .unwrap();
    assert_eq!(r["fact"]["kind"], "CallerBoundary");
    assert_eq!(r["contrast"]["other"], "bb6[0]");
    assert_eq!(r["contrast"]["use_at"], "bb6[4]");
    assert_eq!(
        r["explain"],
        "The arm taken when c is false uses r directly, while the other arm skips that use."
    );
    assert_eq!(
        r["brief"],
        "Direct use of r when c is false. No such use when c is true."
    );
}

#[test]
fn three_different_pattern_moves_feed_one_borrow_end_and_drop() {
    // three: y (_3) comes from t.1, t.2 or t.3. bb1, bb4 and bb5
    // all enter bb6. bb6[6] borrows _3 for formatting. '?3 expires
    // at the normal return of _print. bb10[5] then drops _3.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "or_pattern_join_review");
    let dot = rows
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("y@b3_p0@L3:dot"))
        .collect::<Vec<_>>();
    assert_eq!(dot.len(), 6);
    for (row, (witness, ordinal)) in dot[..3].iter().zip([
        ("bb5[3]", "first"), ("bb4[1]", "second"), ("bb1[3]", "third"),
    ]) {
        for style in ["brief", "explain"] {
            assert!(row[style].as_str().unwrap().starts_with(&format!("With the {ordinal} pattern, ")));
        }
        assert_eq!(row["fact"]["kind"],"Handoff");
        assert_eq!(row["witness"],format!("Point(At({witness}))"));
        assert!(!row["arm"].is_null());
    }
    for (r, (kind, at)) in dot[3..].iter().zip([
        ("Borrow", "Point(At(bb6[6]))"),
        ("End", "Edge(bb9[4], bb10[0])"),
        ("Drop", "Point(At(bb10[5]))"),
    ]) {
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["witness"], at);
        assert!(r["arm"].is_null());
    }
    assert_eq!(dot[3]["fact"]["loan"], dot[4]["fact"]["loan"]);
    assert_eq!(dot[3]["fact"]["loan"]["source"]["name"], "y");
}

#[test]
fn assertions_distinguish_operands_and_the_earlier_success() {
    // c15_01, bb1 builds (_6, _8) then _10 = copy (_5.1: &i32)
    // and _13 = copy (*_10). bb1[22] compares _12 to _13. bb3
    // diverges, bb2 starts the second assertion about *_2.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_01_box_deref");
    let r = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb1[8]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(
        r["route"],
        json!(["bb1[8]", "bb1[9]", "bb1[16]", "bb1[21]", "bb1[22]"])
    );
    assert_eq!(r["fact"]["usage"]["Assertion"]["operand"], 1);
    assert_eq!(
        r["brief"],
        "assert_eq! borrows x immutably and copies the right operand."
    );
    let next = rows
        .iter()
        .find(|r| r["witness"] == "Point(At(bb2[14]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert!(next["label"].is_null());
    assert!(!next["brief"].as_str().unwrap().contains("succeeds"));
    assert_eq!(next["arm"], "bb1[23] -> bb2[0]");
    assert_eq!(next["cue"]["AssertSuccess"]["failure"], "bb3[18]");
    assert!(next["explain"]
        .as_str()
        .unwrap()
        .contains("borrows *y immutably"));
    // c13_06, _18 = copy (_12.0: &Vec<i32>), _21 = &(*_18),
    // PartialEq::eq(move _21, move _22). The failure handler's
    // extra argument in bb13 is not part of this comparison.
    let (_, side) = render_with_census(dir.path(), "c13_06_iter_map_collect", true);
    let r = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["witness"] == "Point(At(bb7[7]))" && r["fact"]["kind"] == "Borrow")
        .unwrap();
    assert_eq!(
        r["route"],
        json!(["bb7[7]", "bb10[2]", "bb10[7]", "bb10[12]", "bb10[15]"])
    );
    assert_eq!(r["fact"]["usage"]["Assertion"]["reborrow"], true);
    assert_eq!(
        r["brief"],
        "assert_eq! borrows v2 immutably. The left operand reborrows it."
    );
    let covered = side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["role"] == "Transport" && o["proof"] == r["id"])
        .collect::<Vec<_>>();
    assert_eq!(covered.len(), 1);
    assert_eq!(covered[0]["transport"]["proof"]["final_at"], "bb10[15]");
}

#[test]
fn a_synthetic_result_arrow_requires_its_exact_unnamed_destination() {
    // main, bb4[10] _9 = <Tweet as Summary>::summarize(move _10)
    // -> bb5. The temporary is dropped in bb8, following _print.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c10_03_trait_impl");
    let r = rows
        .iter()
        .find(|r| r["fact"]["via"]["ForFormatting"].is_object())
        .unwrap();
    assert_eq!(r["mark"], "summarize>(temporary)@L18:arrow:move");
    assert_eq!(r["witness"], "Edge(bb4[10], bb5[0])");
    assert_eq!(r["fact"]["dest"]["id"], json!({"local":9,"projection":[]}));
    assert_eq!(r["explain"],"This temporary receives the value returned by summarize for println! to borrow immutably.");
    assert_eq!(
        r["brief"],
        "println! borrows summarize’s temporary result immutably."
    );
    assert!(rows.iter().any(|d| d["witness"] == "Point(At(bb8[2]))"
        && d["fact"]["place"]["id"] == r["fact"]["dest"]["id"]));
}

#[test]
fn join_result_is_passed_to_unwrap_on_the_receiving_calls_icon() {
    // c13_04 main, _6 = spawn(move _7), _5 = JoinHandle::join(move _6)
    // -> bb5, then _4 = Result::unwrap(move _5). Only this last input
    // belongs on the receiving icon.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c13_04_thread_spawn_move", true);
    let icons = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["role"] == "fn")
        .collect::<Vec<_>>();
    assert_eq!(icons.len(), 3);
    let spawn=icons.iter().find(|r|r["mark"]=="list>thread::spawn@L5:fn:move").unwrap();
    assert_eq!(spawn["fact"]["label"]["Function"]["name"],"thread::spawn");
    assert_eq!(spawn["explain"], "thread::spawn");
    assert_eq!(spawn["brief"], "thread::spawn");
    let join=icons.iter().find(|r|r["mark"].as_str().unwrap().starts_with("join>@L6:fn:call#occ-")).unwrap();
    assert_eq!(join["fact"]["callee"],"spawn");
    assert_eq!(join["fact"]["receiver"],"join");
    assert_eq!(join["route"],json!(["bb3[7]","bb4[1]"]));
    let r = icons.iter().find(|r|r["mark"]=="unwrap>@L7:fn:call").unwrap();
    assert_eq!(r["mark"], "unwrap>@L7:fn:call");
    assert_eq!(r["home"], "Operand(bb5[1])");
    assert_eq!(r["route"], json!(["bb4[1]", "bb5[1]"]));
    assert_eq!(r["fact"]["passed"]["local"], 5);
    assert_eq!(
        r["explain"],
        "The result of join moves to unwrap."
    );
    assert_eq!(r["brief"], "Move from join’s result to unwrap.");
    assert!(a["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["proof"] == r["id"] && o["stmt"] == "4#Init@bb4[1]~bb5[0]/result"));
}

#[test]
fn return_arrows_distinguish_a_builder_a_component_and_an_integer_cast() {
    // _0 = must_use::<String>(move _2) at the outer format! expansion.
    // _0 = User { active: const true, username: move _3, email: move _4 }.
    // _3 = String::len(move _4) -> bb1, _0 = move _3 as i32 (IntToInt).
    for (name, home, route, e, b) in [
        (
            "c10_03_trait_impl",
            "bb4[3]",
            json!(["bb4[3]"]),
            "This function returns the String that format! builds.",
            "The formatted String is returned.",
        ),
        (
            "c5_03_build_user_shorthand",
            "bb0[4]",
            json!(["bb0[4]"]),
            "A constant goes into field active of the return value.",
            "field active of the return value receives a constant.",
        ),
        (
            "c9_08_unwrap_or_else",
            "bb1[1]",
            json!(["bb0[3]", "bb1[1]"]),
            "The return value is the result of len cast to i32.",
            "len’s result is returned as i32.",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, a) = render_with_census(dir.path(), name, true);
        let r = a["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["role"] == "arrow" && r["home"] == format!("Operand({home})"))
            .unwrap();
        assert_eq!(r["route"], route);
        assert_eq!(r["explain"], e);
        assert_eq!(r["brief"], b);
        assert_eq!(r["fact"]["dest"]["id"]["local"], 0);
        assert!(a["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == home));
    }
}

#[test]
fn call_logos_follow_the_for_and_question_mark_language_items() {
    // first_word: _6 = Iterator::enumerate(move _7),
    // _5 = IntoIterator::into_iter(move _6).
    // sum: _5 = str::parse(move _6), _4 = Try::branch(move _5).
    // The Continue target of switchInt at bb2[3] makes the second
    // parse call in bb5, and only that call supplies _14 to bb8.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, call, receiver, slot, explain) in [
        (
            "c4_07_first_word_loop",
            "bb2[1]",
            "bb3[1]",
            6,
            "The result of enumerate moves to the for loop.",
        ),
        (
            "x15_question_in_main_style",
            "bb0[5]",
            "bb1[1]",
            5,
            "The result of parse moves to the ? operator.",
        ),
        (
            "x15_question_in_main_style",
            "bb5[12]",
            "bb8[1]",
            14,
            "The result of parse moves to the ? operator.",
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["role"] == "fn" && r["route"] == json!([call, receiver]))
            .unwrap();
        assert_eq!(r["fact"]["passed"]["local"], slot);
        assert_eq!(r["home"], format!("Operand({call})"));
        assert_eq!(r["explain"], explain);
        if slot == 14 {
            assert_eq!(r["arm"], "bb2[3] -> bb5[0]");
        }
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == receiver));
    }
}

#[test]
fn a_handoff_as_input_does_not_suppress_the_next_handoff_as_result() {
    // shoes_in_size _4 = into_iter(move _5), _3 = filter(move _4, move _6),
    // _0 = collect(move _3). Both deliveries have different normal edges.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_07_into_iter_filter");
    for (slot, callee, receiver) in [(4, "into_iter", "filter"), (3, "filter", "collect")] {
        let relays = rows
            .iter()
            .filter(|r| {
                r["fact"]["kind"] == "Relay"
                    && r["fact"]["callee"] == callee
                    && r["fact"]["receiver"] == receiver
            })
            .collect::<Vec<_>>();
        assert_eq!(relays.len(), 1);
        assert_eq!(relays[0]["fact"]["passed"]["local"], slot);
    }
    // main: _2 = box_assume_init_into_vec_unsafe(move _3),
    // _1 = RefCell::<Vec<i32>>::new(move _2).
    let (_, rows) = render(dir.path(), "c15_07_refcell_borrow_mut");
    let r = rows
        .iter()
        .find(|r| r["fact"]["via"]["WithInputs"]["producer"] == "vec!")
        .unwrap();
    assert_eq!(r["fact"]["via"]["WithInputs"]["first"]["call"], "bb2[1]");
    assert_eq!(
        r["fact"]["via"]["WithInputs"]["first"]["temporary"]["local"],
        2
    );
    assert_eq!(r["witness"], "Edge(bb3[1], bb4[0])");
}

#[test]
fn a_reborrow_names_only_the_actual_deref_target() {
    // longest(move _4, move _8) reborrows the two &str destinations
    // of <String as Deref>::deref. iter_mut takes &mut [i32].
    // <MyBox<String> as Deref>::deref gives &String, then the
    // second deref takes &_7's referent and returns &str for hello.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, call, ty, slot, receiver, kind) in [
        (
            "c10_07_longest_inner_scope",
            "bb2[8]",
            "str",
            1,
            "longest",
            "Shared",
        ),
        (
            "c10_07_longest_inner_scope",
            "bb3[8]",
            "str",
            2,
            "longest",
            "Shared",
        ),
        (
            "c13_08_iter_mut",
            "bb3[9]",
            "[i32]",
            1,
            "iter_mut",
            "Mutable",
        ),
        (
            "c15_04_mybox_deref_coercion",
            "bb2[11]",
            "String",
            1,
            "deref",
            "Shared",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Relay"
                    && r["witness"]
                        .as_str()
                        .unwrap()
                        .starts_with(&format!("Edge({call},"))
            })
            .unwrap();
        assert_eq!(r["fact"]["receiver"], receiver);
        assert_eq!(r["fact"]["argument"], slot);
        assert_eq!(r["fact"]["mode"]["Reborrow"]["kind"], kind);
        assert_eq!(r["fact"]["mode"]["Reborrow"]["target"], ty);
        assert_eq!(r["adjustment"]["standard"],ty!="String");
        let on_mark=rows.iter().filter(|p|p["node"]==r["node"])
            .map(|p|p["explain"].as_str().unwrap()).collect::<Vec<_>>().join(" ");
        match receiver{
            "longest"=>assert_eq!(on_mark,format!("longest borrows string{slot} immutably as {}.",if slot==1{"x"}else{"y"})),
            "iter_mut"=>assert!(on_mark.starts_with("iter_mut borrows v mutably.")),
            "deref"=>assert_eq!(on_mark,"The call borrows m immutably to supply a reference for name in hello."),
            _=>unreachable!()
        }
    }
}

#[test]
fn two_immutable_aliases_keep_their_own_reborrows_at_the_source_exit() {
    // alias_d_copy: _2 = &'?4 _1, _3 = copy _2.
    // '?5 borrows (*_2), '?8 borrows (*_3). All three regions
    // include _print at bb6[4] and exclude its continuation bb7[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "alias_d_copy");
    let at = rows
        .iter()
        .filter(|r| {
            r["fact"]["link"]["holder"].is_object() &&
                r["mark"].as_str().unwrap().starts_with(&format!("{}@L12:dot:",r["fact"]["link"]["holder"]["name"].as_str().unwrap()))
        })
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 2);
    for (i, name, read, copies) in [
        (0, "x", "bb1[12]", json!([])),
        (1, "y", "bb2[6]", json!(["bb1[5]"])),
    ] {
        let r = at[i];
        assert_eq!(r["witness"], "Edge(bb6[4], bb7[0])");
        assert_eq!(r["fact"]["loan"]["issue"], read);
        assert_eq!(r["fact"]["link"]["input"]["issue"], "bb1[2]");
        assert_eq!(r["fact"]["link"]["holder"]["name"], name);
        assert_eq!(r["fact"]["link"]["copies"], copies);
        assert_eq!(
            r["brief"],
            format!(
                "Both immutable reborrows of *{name} (s) for argument {} of two end.",
                i + 1
            )
        );
    }
}

#[test]
fn a_single_call_can_carry_two_distinct_borrow_issuances() {
    // _8 = &'?5 (*_2), _7 = &'?6 (*_8), then deref(move _7).
    // These immutable reborrows have no BorrowIndex in the NLL dump.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "alias_d_copy", true);
    let rec = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["usage"]["Argument"]["second"]["at"] == "bb1[13]")
        .unwrap();
    assert_eq!(rec["fact"]["loan"]["region"], 5);
    assert_eq!(rec["fact"]["usage"]["Argument"]["region"], 6);
    assert_eq!(
        rec["fact"]["usage"]["Argument"]["second"]["index"],
        Value::Null
    );
    assert_eq!(rec["route"], json!(["bb1[12]", "bb1[13]", "bb1[14]"]));
    assert_eq!(
        rec["brief"],
        "*x borrowed (immutable), then reborrowed for the conversion (immutable)."
    );
    assert_eq!(rec["written"], "Coercion");
    assert_eq!(rec["fact"]["to"]["Call"]["callee"], "deref");
    assert_eq!(rec["explain"], "Rust takes an immutable reference to *x and makes an immutable reborrow for the conversion.");
    for (cut, member) in [("bb1[12]", 0), ("bb1[13]", 1)] {
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == rec["id"]
                && o["role"] == "Borrow"
                && o["member"] == member
                && o["stmt"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("@{cut}/loan"))));
    }
}

#[test]
fn two_reborrows_through_one_alias_end_with_distinct_argument_numbers() {
    // main: _7 = &'?5 (*_2) -> _6 -> _5 -> _4,
    // _11 = &'?8 (*_2) -> _10 -> _9 -> _8. The call to two
    // takes (move _4, move _8). Both expire on bb6[4] -> bb7.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "proof_reborrow_issues");
    for (read, slot) in [("bb1[9]", 1), ("bb2[6]", 2)] {
        let r = rows
            .iter()
            .find(|r| r["fact"]["kind"] == "End" && r["fact"]["loan"]["issue"] == read)
            .unwrap();
        assert_eq!(r["witness"], "Edge(bb6[4], bb7[0])");
        assert_eq!(r["fact"]["link"]["prepared"]["argument"], slot);
        assert_eq!(r["fact"]["link"]["prepared"]["route"][4], "bb3[2]");
        assert_eq!(
            r["brief"],
            format!("Both immutable reborrows of *x (s) for argument {slot} of two end.")
        );
    }
}

#[test]
fn an_exit_drop_can_also_end_the_guard_loan() {
    // loop_in_arm stores the break value (_7 = move _2), then
    // drops _9. ElaborateDrops retains drop(_9) on this arm.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_join_boundaries_1966");
    let v = rows
        .iter()
        .filter(|r| {
            r["mark"].as_str().unwrap().starts_with("_guard@b15_p3@L80")
                && r["fact"]["kind"] == "Drop"
        })
        .collect::<Vec<_>>();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0]["witness"], "Point(At(bb3[10]))");
    assert_eq!(v[0]["departure"], "bb3[9]");
    assert_eq!(v[0]["brief"], "When flag is true, _guard goes out of scope. Resource dropped.");
    assert!(v[0]["context"]
        .as_str()
        .unwrap()
        .contains("OnEdge(bb3[10], bb4[0])"));
}

#[test]
fn scope_on_a_shared_terminal_keeps_the_other_columns_drop() {
    // g breaks after the comparison, drops _15, then kills _14.
    // The drop survives elaboration at bb8[3].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "collection_drop_holds_exit");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "w@L23:dot:exit_path_drop" && r["fact"]["kind"] == "Drop")
        .unwrap();
    assert_eq!(r["departure"], "bb10[1]");
    assert_eq!(r["witness"], "Point(At(bb10[3]))");
    assert_eq!(
        r["brief"],
        "When *x == 0, w goes out of scope. Resource dropped."
    );
    assert_eq!(r["explain"], "When *x == 0, w goes out of scope. Its resource is dropped.");
    assert!(r["evidence"].as_str().unwrap().contains("no real path from"));
    assert!(r["context"].as_str().unwrap().contains("At(bb15[1])"));
}

#[test]
fn several_terminal_inputs_on_one_normal_return() {
    // infor: len, cast, checked addition -> _0, then drop(_15),
    // drop(_6) and drop(_2). The drop of moved _1 is eliminated.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "breakless_loop_return_1041");
    let at = rows
        .iter()
        .filter(|r| {
            r["body"] == 9 && r["fact"]["kind"] == "Drop" && r["fact"]["exit"] == json!([11, 0])
        })
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 3);
    for (local, cut, name) in [
        (15, "bb11[4]", "u"),
        (6, "bb16[5]", "this iterator"),
        (2, "bb18[2]", "f"),
    ] {
        let r = at
            .iter()
            .find(|r| r["fact"]["place"]["id"]["local"] == local)
            .unwrap();
        assert_eq!(r["witness"], format!("Point(At({cut}))"));
        assert_eq!(r["label"], "If the loop gets an item, ");
        assert_eq!(r["scope_anchor"].is_number(),local==15);
        assert_eq!(r["brief"], match local{
            6=>"If the loop gets an item, this iterator dropped.".to_owned(),
            15=>"u goes out of scope. Resource dropped.".to_owned(),
            _=>format!("If the loop gets an item, {name} goes out of scope. Resource dropped.")});
        for sample in ["bb9[3]", "bb10[4]", "bb11[0]"] {
            assert!(r["context"]
                .as_str()
                .unwrap()
                .contains(&format!("Before({sample})")));
        }
    }
}

#[test]
fn replacement_at_the_common_merge_follows_both_arms() {
    // bb16[9] selects bb17 or bb21. Both runs end in goto bb25.
    // Elaboration retains drop(_37) and then _37 = move _50.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "assign_branch_holder_1455");
    let pair = rows
        .iter()
        .filter(|r| r["mark"].as_str().unwrap().starts_with("v@L29:dot:"))
        .collect::<Vec<_>>();
    // The value of each arm arrives with that write, too.
    assert!(pair[2..].iter().all(|r| r["fact"]["kind"] == "Handoff" && r["delivery"] == "bb26[0]"));
    assert_eq!(pair.len(), 6);
    for (r, kind, cut) in [(pair[0], "Drop", "bb25[1]"), (pair[1], "Store", "bb26[0]")] {
        assert_eq!(r["fact"]["kind"], kind);
        assert_eq!(r["witness"], format!("Point(At({cut}))"));
        assert_eq!(r["arm"], Value::Null);
        assert!(r["context"].as_str().unwrap().contains("Before(bb25[0])"));
        assert!(r["evidence"]
            .as_str()
            .unwrap()
            .contains("all legs of bb16[9] rejoin at bb25[0]"));
    }
    assert_eq!(
        pair[0]["explain"],
        "Rust drops the old value in v before replacing it."
    );
}

#[test]
fn call_marker_carries_input_before_the_transfer_to_into_iter() {
    // Each method returns an iterator. The IntoIterator lang item
    // consumes that very local on its sole normal return edge.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, method, input, call, into, tmp) in [
        (
            "c13_08_iter_mut",
            "iter_mut",
            "bb3[9]",
            "bb4[2]",
            "bb5[1]",
            6,
        ),
        (
            "c8_11_string_chars",
            "chars",
            "bb1[7]",
            "bb2[2]",
            "bb3[1]",
            3,
        ),
        (
            "c8_14_hashmap_entry",
            "split_whitespace",
            "bb1[5]",
            "bb1[6]",
            "bb2[1]",
            5,
        ),
    ] {
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let rows = side["records"].as_array().unwrap();
        let r = rows
            .iter()
            .find(|r| r["fact"]["mode"]["ForLoop"] == "Move" && r["route"] == json!([call, into]))
            .unwrap();
        assert_eq!(r["role"], "call");
        assert_eq!(r["fact"]["passed"]["local"], tmp);
        assert_eq!(
            r["explain"],
            format!("The result of {method} moves to the for loop.")
        );
        let prior = rows
            .iter()
            .find(|p| p["node"] == r["node"] && p["delivery"] == call)
            .unwrap();
        assert!(prior["range"][1].as_u64().unwrap() < r["range"][0].as_u64().unwrap());
        assert_eq!(prior["node"], r["node"]);
        assert!(prior["witness"].as_str().unwrap().contains(input));
        assert_eq!(prior["delivery"], call);
        assert!(side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["proof"] == r["id"]
                && o["role"] == "Transport"
                && o["transport"]["proof"]["final_at"] == into));
    }
}

#[test]
fn a_static_read_has_an_address_and_a_named_const_does_not() {
    let dir = tempfile::tempdir().unwrap();
    // In main rustc uses _1 = const MAX_POINTS directly.
    let (_, rows) = render(dir.path(), "m_18_const");
    let c = rows
        .iter()
        .find(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "MAX_POINTS")
        .unwrap();
    assert_eq!(c["route"], json!(["bb0[1]"]));
    assert_eq!(
        c["explain"],
        "x now holds a copy of MAX_POINTS."
    );
    // _2 = const {alloc2: &&str}, _1 = copy (*_2).
    // The dump identifies alloc2 as static GREETING.
    let (_, side) = render_with_census(dir.path(), "x09_static_item", true);
    let g = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["origin"]["StaticRead"]["item"] == "GREETING")
        .unwrap();
    assert_eq!(g["route"], json!(["bb0[2]", "bb0[3]"]));
    assert_eq!(
        format!("{} {}",side["records"].as_array().unwrap().iter().find(|p|p["phrase"]=="StaticSource" &&
            p["node"]==g["node"] && p["witness"]==g["witness"]).unwrap()["explain"].as_str().unwrap(),g["explain"].as_str().unwrap()),
        "g now holds a copy of the immutable reference in the static GREETING."
    );
    assert_eq!(
        side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row["proof"] == g["id"] && row["role"] == "Transport")
            .count(),
        1
    );
    // EMPTY has type Vec<i32>. It is not a primitive Copy constant.
    let (_, rows) = render(dir.path(), "const_static_read");
    assert!(!rows
        .iter()
        .any(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "EMPTY"));
    assert_eq!(
        rows.iter()
            .filter(|r| r["fact"]["origin"]["NamedConstant"]["item"] == "LIMIT")
            .count(),
        2
    );
}

#[test]
fn generic_fn_traits_take_the_actual_receiver_and_argument_tuple() {
    // Fn::call on &_1, FnMut::call_mut on &mut _1, and
    // FnOnce::call_once on a move of _1. All pass _3 as a tuple.
    let dir = tempfile::tempdir().unwrap();
    for (fixture, kind, text) in [
        (
            "c13_05_closure_to_fn",
            "Fn",
            "The Fn call takes an immutable reference to f.",
        ),
        (
            "bkfix3_review",
            "FnMut",
            "The FnMut call takes a mutable reference to f.",
        ),
        (
            "closure_arg_move_captures",
            "FnOnce",
            "Move from f to the FnOnce call.",
        ),
    ] {
        let (_, rows) = render(dir.path(), fixture);
        let r = rows
            .iter()
            .find(|r| {
                r["fact"]["to"]["Invocation"]["kind"] == kind && r["witness"] == "Point(At(bb0[1]))"
            })
            .unwrap();
        assert_eq!(r["explain"], text);
        assert_eq!(r["delivery"], "bb0[4]");
        assert!(rows.iter().any(|p| p["body"] == r["body"]
            && p["witness"] == "Edge(bb0[4], bb1[0])"
            && p["explain"] == "The call to f supplies this function’s return value."));
    }
}

#[test]
fn boxed_trait_object_receiver_is_not_a_concrete_closure() {
    // plain: _7 = &_2, _8 = (1,), _6 = <Box<dyn Fn> as Fn>::call(move _7, move _8).
    check(
        "boxed_closure_borrow_1104",
        &[
            (
                "k@L46:call:",
                "The Fn call takes an immutable reference to k.",
                "k borrowed for the Fn call (immutable).",
            ),
            ("k>a@L46:arrow:", "a receives the value returned by k.", "k"),
        ],
        &["the closure in k."],
    );
}

#[test]
fn each_argument_has_its_own_pair_of_region_exits() {
    // In main _17 = &'?7 (*_2), _16 = &'?8 (*_17).
    // The second operand uses _21 = &'?10 (*_2), _20 = &'?11 (*_21).
    // All four regions include bb14[4] but exclude bb15[0].
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "alias_d_repeat", true);
    for (argument, a, b, region) in [(1, "bb8[5]", "bb8[6]", 8), (2, "bb10[6]", "bb10[7]", 11)] {
        let r = side["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["fact"]["secondary"]["site"]["at"] == b)
            .unwrap();
        assert_eq!(r["fact"]["loan"]["issue"], a);
        assert_eq!(r["witness"], "Edge(bb14[4], bb15[0])");
        assert_eq!(r["fact"]["secondary"]["region"], region);
        assert_eq!(r["label"],"On each pass, ");
        assert_eq!(r["scope_anchor"].is_number(),argument==2);
        let heading=if argument==1 {"On each pass, the"}else{"The"};
        assert_eq!(r["brief"],format!("{heading} immutable borrow of *x and its reborrow for argument {argument} of two end."));
        let mut slots = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["proof"] == r["id"] && o["role"] == "BorrowEnd")
            .map(|o| o["member"].as_u64().unwrap())
            .collect::<Vec<_>>();
        slots.sort_unstable();
        assert_eq!(slots, [0, 1]);
    }
}

#[test]
fn an_unnamed_argument_still_needs_the_exact_formatting_field_and_shared_borrow() {
    // _9 = summarize(...), _8 = &'?7 _9, _7 = (move _8,),
    // _13 = &'?8 (*(_7.0: &String)), new_display(move _13).
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c10_03_trait_impl", true);
    let obligation = a["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["stmt"] == "10#transport:4")
        .unwrap();
    let r = &a["records"][obligation["proof"].as_u64().unwrap() as usize];
    let via = &r["fact"]["via"]["ForFormatting"];
    assert_eq!(via["loan"]["region"], 7);
    assert_eq!(via["loan"]["source"], r["fact"]["dest"]);
    assert_eq!(via["formatting"]["field"], 0);
    assert_eq!(via["formatting"]["passed"]["local"], 13);
    assert_eq!(
        r["route"],
        json!(["bb4[10]", "bb5[1]", "bb5[2]", "bb5[8]", "bb5[9]"])
    );
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("println! to borrow immutably"));
}

#[test]
fn shared_exit_keeps_the_original_format_operand_distinct() {
    // stored: _14 borrows _4 for push. _20 independently borrows
    // _4 for _18.1, then _26 borrows *_18.1 for new_display.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_operand_loans_1657");
    let e: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb9[4], bb10[0])" && r["fact"]["loan"]["source"]["name"] == "c"
        })
        .collect();
    assert_eq!(e.len(), 2);
    let a = e
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb4[2]")
        .unwrap();
    let b = e
        .iter()
        .find(|r| r["fact"]["loan"]["issue"] == "bb5[10]")
        .unwrap();
    assert_eq!(a["node"], b["node"]);
    assert!(a["fact"]["operand"].is_null());
    let f = &b["fact"]["operand"]["Formatting"];
    assert_eq!(f["field"], 1);
    assert_eq!(f["builder"], "bb6[4]");
    assert_eq!(
        b["brief"],
        "The immutable borrow of c for formatting ends on return in println!."
    );
    assert_ne!(a["explain"], b["explain"]);
}

#[test]
fn possible_end_names_only_its_own_original_holder() {
    // if_let_ref_default: _2 (d2) = &'?4 _1 and _5 = &'?5 _1.
    // The loans enter bb5 on different predecessors.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_binding_value_1327");
    let ends: Vec<_> = rows
        .iter()
        .filter(|r| r["mark"] == "s2@L18:dot:static_reacquire")
        .collect();
    assert_eq!(ends.len(), 2);
    for (region, present, text) in [
        (
            4,
            "bb4[4]",
            "A possible immutable borrow of s2 created for d2 ends.",
        ),
        (5, "bb3[4]", "A possible immutable borrow of s2 ends."),
    ] {
        let r = ends
            .iter()
            .find(|r| r["fact"]["loan"]["region"] == region)
            .unwrap();
        assert_eq!(r["fact"]["possible"]["present"], present);
        assert_eq!(r["brief"], text);
    }
}

#[test]
fn immediate_receiver_between_shared_uses_has_its_own_exit() {
    // _11 = &'?11 mut _2. push(move _11, const '1') -> bb5.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "repoint_occurrences");
    let r = rows
        .iter()
        .find(|r| {
            r["witness"] == "Edge(bb4[5], bb5[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["issue"] == "bb4[4]"
        })
        .unwrap();
    assert_eq!(r["fact"]["operand"]["Parameter"], 1);
    assert_eq!(r["input"]["receiver"], true);
    assert_eq!(r["brief"], "The mutable borrow of s ends on return from push.");
    assert_eq!(
        r["explain"],
        "The mutable borrow of s ends when push returns."
    );
}

#[test]
fn nested_pair_of_reborrow_arguments_identifies_both_endings() {
    // _105 and _107 borrow _1. Reborrows _104 and _106 enter
    // longest in order. Both original regions end as take_gen returns.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/rv3_1969_00016");
    let pair: Vec<_> = rows
        .iter()
        .filter(|r| {
            r["witness"] == "Edge(bb50[2], bb51[0])"
                && r["fact"]["kind"] == "End"
                && r["fact"]["loan"]["source"]["name"] == "s"
        })
        .collect();
    assert_eq!(pair.len(), 2);
    for (i, issue, via) in [(1, "bb49[11]", "bb49[12]"), (2, "bb49[15]", "bb49[16]")] {
        let r = pair
            .iter()
            .find(|r| r["fact"]["loan"]["issue"] == issue)
            .unwrap();
        assert_eq!(
            r["fact"]["operand"]["Reborrow"]["route"],
            json!([issue, via, "bb49[17]"])
        );
        let name = if i == 1 { "a" } else { "b" };
        assert_eq!(r["fact"]["operand"]["Reborrow"]["argument"], i);
        assert_eq!(r["input"]["name"], name);
        assert_eq!(r["explain"],format!("The immutable borrow of s used for {name} in longest ends when take_gen returns."));
        assert!(r["brief"]
            .as_str()
            .unwrap()
            .contains(&format!("{name} in longest")));
    }
}

#[test]
fn conditions_include_the_whole_route_to_the_move() {
    // A guard, two range comparisons, short-circuit and let-chain
    // respectively. In each case the last switch alone includes paths
    // that cannot reach the move of s.
    for (src, label) in [
        (
            "fn f(n:i32,s:String)->i32 {match n {x if x>5=>0,3=>1,_=>{drop(s);2}}}",
            "In the _ arm, ",
        ),
        (
            "fn f(n:i32,s:String)->i32 {match n {1..=5=>0,7=>1,_=>{drop(s);2}}}",
            "In the _ arm, ",
        ),
        (
            "fn f(a:bool,b:bool,s:String){if a && b {drop(s)}}",
            "When a is true and b is true, ",
        ),
        (
            "fn f(n:i32,m:i32,s:String){if n>0 && m>0 {drop(s)}}",
            "When n>0 and m>0, ",
        ),
        (
            "fn f(p:Option<i32>,n:i32,s:String){if let Some(x)=p && n>0 {drop(s)}}",
            "When matching Some and n>0, ",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, audit) = render_source(dir.path(), "conditions", src, false);
        let movement = audit["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["fact"]["kind"] == "Move" && p["fact"]["source"]["name"] == "s")
            .unwrap_or_else(|| panic!("{src}"));
        for style in ["explain", "brief"] {
            let text = movement[style].as_str().unwrap();
            assert!(text.starts_with(label), "{src} {text}");
        }
    }
}

#[test]
fn wildcard_after_guard_names_the_arm() {
    // The otherwise successor also requires the guard to be false.
    check(
        "c6_10_match_guard",
        &[(
            "msg@L6",
            "In the _ arm, msg holds an immutable reference to a string literal once the let ends on L7.",
            "In the _ arm, msg holds a string literal once the let ends on L7.",
        )],
        &["For values other than 0", "msg now holds"],
    );
}

#[test]
fn reborrow_keeps_the_recipient_live() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "bk1_book_pass");
    let r = rows
        .iter()
        .find(|r| r["contrast"]["recipient"][0]["name"] == "best")
        .unwrap();
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("best gets a reborrow through other"));
    assert!(r["brief"]
        .as_str()
        .unwrap()
        .contains("best reborrows through other"));
    assert!(rows.iter().all(|p| !p["explain"]
        .as_str()
        .unwrap()
        .contains("function needs other")));
}

#[test]
fn shared_permission_prohibits_mutation_moves_and_replacement() {
    // Copying v.len() before the match is accepted. drop(v),
    // v = vec![], v.push(6) and &mut v give E0505, E0506 or E0502.
    check(
        "c8_03_vec_get_match",
        &[(
            "v@L3-4:line:",
            "Rust keeps v immutably borrowed for uses of third. You can read v, but can’t move, reassign or mutably borrow it.",
            "third keeps v immutably borrowed.",
        )],
        &["prevents replacing it here", "borrowed through third", "borrowed immutably through third"],
    );
}

#[test]
fn contents_missing_in_only_one_entry_to_else() {
    // bb2 -> bb11 preserves *b. bb5 -> bb9 -> bb10 -> bb11 has
    // moved it at bb4[4]. Both &b and &*b in else give E0382.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/if_let_chain_box_move");
    let hits: Vec<_> = rows
        .iter()
        .filter(|p| {
            p["mark"]
                .as_str()
                .unwrap()
                .starts_with("b@L12-14:branch_line:full_privilege")
                && p["fact"]["access"]["BoxContents"]["possible"] == true
        })
        .collect();
    assert_eq!(hits.len(), 2);
    for hit in hits {
        assert!(hit["witness"].as_str().unwrap().contains("Before(bb11[0])"));
        assert!(hit["explain"]
            .as_str()
            .unwrap()
            .contains("still owns its allocation"));
        assert!(hit["brief"].as_str().unwrap().contains("No whole use"));
    }
}

#[test]
fn conditional_refill_does_not_restore_every_path() {
    // Assigning pair.left before &pair suffices, and pair.right
    // remains readable. A conditional assignment gives E0382 after
    // the join. The same distinction applies to [String; 2].
    for (file, marks, missing) in [
        (
            "edition2024/assignment_review_p4",
            &["pair@L55-56:line", "pair@L56-57:line"][..],
            "pair.left",
        ),
        (
            "scope_drop_review",
            &["a@b7_p0@L13-15:branch_line"][..],
            "a[0]",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, rows) = render(dir.path(), file);
        for &mark in marks {
            let r = rows
                .iter()
                .find(|r| r["mark"].as_str().unwrap().starts_with(mark))
                .unwrap();
            let r=if mark.ends_with("branch_line"){assert_stroke_duplicate(&rows,r,"/line")}else{r};
            assert_eq!(r["fact"]["access"]["Refilled"]["part"]["name"], missing);
            assert!(r["explain"]
                .as_str()
                .unwrap()
                .contains("definitely initialized again"));
        }
    }
}

#[test]
fn a_final_component_move_changes_the_whole_place() {
    // bb4[4] moves pair.0. Only bb4[6] also leaves pair.1
    // uninitialized. A whole borrow and both field borrows give E0382.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_07_tuple_var_destructure_move");
    let moved: Vec<_> = rows
        .iter()
        .filter(|r| r["fact"]["kind"] == "FieldsMoved")
        .collect();
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0]["witness"], "Point(AfterNormal(bb4[6]))");
    assert_eq!(moved[0]["mark"], "pair@L3:dot:move");
    assert_eq!(moved[0]["fact"]["paths"].as_array().unwrap().len(), 2);
}

#[test]
fn joins_keep_moved_ancestors_and_fresh_storage_distinct() {
    check(
        "skip_field_move_fresh_loop_1869",
        &[
            (
                "other@L13-15:line",
                "other may have been moved out.",
                "No further read of this binding.",
            ),
            (
                "other@L13:dot:branch_join",
                "Only some incoming paths leave it initialized",
                "isn’t initialized on every path",
            ),
        ],
        &[],
    );
    check(
        "skip_field_move_guards_1869",
        &[(
            "other@b11_p1.inner.r@L23:dot:branch_join",
            "You can’t read other.inner.r through it.",
            "a possible move of other.inner prevents reading other.inner.r",
        )],
        &[],
    );
}

#[test]
fn classify_only_internal_macro_results() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_source(
        dir.path(),
        "macro_argument",
        r#"
        fn make() -> String { String::new() }
        fn main(){let s=make(); let t=make(); println!("{} {} {}",s,t,make());}
    "#,
        true,
    );
    let all = side["obligations"].as_array().unwrap();
    let results: Vec<_> = all.iter().filter(|x| x["role"] == "Result").collect();
    assert!(results.iter().any(|x| x["c1"]["macro"]
        .as_str()
        .is_some_and(|name| name.contains("println"))));
    assert!(
        results.iter().filter(|x| x["c1"].is_null()).count() >= 3,
        "{results:#?}"
    );
    assert!(all
        .iter()
        .filter(|x| x["role"] != "Result")
        .all(|x| x["c1"].is_null()));
    assert!(all
        .iter()
        .any(|x| x["role"] == "Borrow" && !x["proof"].is_null()));
}

#[test]
fn only_the_final_operand_read_can_be_last() {
    // rustc must preserve r through the second call. Moving s between
    // the calls gives E0505. Moving s after both calls compiles.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_source(
        dir.path(),
        "two_reads",
        r#"
        fn show(_: &String){}
        fn main(){
            let s=String::from("s");
            let r=&s;
            show(r);
            show(r);
            drop(s);
        }
    "#,
        true,
    );
    // The independent binding pass can quarantine a candidate
    // before it reaches the SVG. The producer itself must also
    // reject the first show(r), which has r live on exit.
    for candidate in side["unproved"].as_array().unwrap() {
        assert!(!(candidate["reason"] == "compiler occurrence mismatch"
            && candidate["fact"]["kind"] == "LastUse"
            && candidate["fact"]["holder"]["name"] == "r"), "{candidate}");
    }
    let last: Vec<_> = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["fact"]["kind"] == "LastUse" && r["fact"]["holder"]["name"] == "r")
        .collect();
    assert_eq!(last.len(), 1, "{last:#?}");
    assert!(
        last[0]["mark"].as_str().unwrap().contains("@L7:"),
        "{last:#?}"
    );
}

#[test]
fn assert_companion_temporary_drops_only_after_success() {
    // bb7[7] and bb10[1] borrow _4 and _15. bb10[2] packs them
    // in order. The true edge of bb11 enters bb12, which drops _15.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c13_06_iter_map_collect", true);
    let rows = a["obligations"].as_array().unwrap();
    let o = rows
        .iter()
        .find(|o| o["role"] == "TempDrop" && o["effect"]["slot"]["Place"]["local"] == 15)
        .unwrap();
    let r = &a["records"][o["proof"].as_u64().unwrap() as usize];
    assert_eq!(r["witness"], "Point(At(bb12[6]))");
    assert_eq!(r["role"], "dot");
    assert!(r["mark"].as_str().unwrap().starts_with("v2@L4:"));
    for k in ["explain", "brief"] {
        let text = r[k].as_str().unwrap();
        assert!(
            text.contains("right operand") && !text.contains("succeeds") && r["cue"]["AssertSuccess"].is_object(),
            "{text}"
        )
    }
}

#[test]
fn preferred_column_for_a_field_end_is_the_field() {
    // bb1[3] takes the address of _1.1, unlike bb0[10] borrowing
    // all of _1. Both regions end after the same _print call.
    check(
        "c10_02_generic_struct_method",
        &[
            (
                "p.y@L14:dot",
                "borrow of p.y ends",
                "The immutable borrow of p.y ends on return in println!.",
            ),
            ("p@L14:dot", "borrow of p ends", "The immutable borrow of p ends on return in println!."),
        ],
        &[],
    );
}

#[test]
fn nested_diamond_move_is_not_silent_on_either_piece() {
    // bb6[1] moves (_1 as Some).0 before testing c. Both successors
    // reach bb13 without any assignment to a.
    check(
        "match_arm_binding_if_same_line",
        &[
            (
                "a@L5-7:branch_line",
                "The String in a was moved out, so you can’t use a as a whole.",
                "No whole use of a.",
            ),
            (
                "a@L7-9:branch_line",
                "The String in a was moved out, so you can’t use a as a whole.",
                "No whole use of a.",
            ),
        ],
        &[],
    );
}

#[test]
fn a_chain_has_one_normal_receipt_for_each_invocation() {
    // Nested String::from -> shout -> shout. The inner receipt must
    // precede the outer call, even though both land on one arrow.
    let dir = tempfile::tempdir().unwrap();
    let (svg, a) = render_with_census(dir.path(), "x14_nested_string_fn", true);
    let doc = Document::parse(&svg).unwrap();
    let arrow = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|s| s.starts_with("shout>s@") && s.contains(":arrow"))
        })
        .unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        let line = arrow.attribute(style).unwrap();
        assert!(
            line.contains("another shout") && !line.contains("String::from"),
            "{line}"
        );
    }
    // The inner call belongs to the actual argument handoff.
    assert!(a["records"].as_array().unwrap().iter().any(|r|
        r["role"]=="fn" && r["mark"].as_str().unwrap().starts_with("shout>@L6:fn:call#occ-")
        && r["fact"]["callee"]=="String::from" && r["fact"]["receiver"]=="shout"
        && r["fact"]["argument"]==1 && ["explain","brief"].iter().all(|k|r[*k].as_str().unwrap().contains("String::from"))));
    for o in a["obligations"].as_array().unwrap() {
        if o["role"] == "Result" && o["c1"].is_null() {
            assert!(o["proof"].is_number(), "{o:?}")
        }
    }
    check(
        "c15_02_cons_list",
        &[(
            "Box::new>list",
            "moves to the second field of Cons(…) in list.",
            "Move from Box::new’s result to the second field of Cons(…) in list.",
        ),(
            "Box::new>@L9:fn:call#occ-",
            "The inner Box moves into Cons(…), which moves into the outer Box::new.",
            "The inner Box moves into Cons(…), which moves into the outer Box::new.",
        )],
        &[],
    );
}

#[test]
fn nested_guard_reborrows_keep_mutability_and_receiver() {
    // bb5[1] DerefMut::deref_mut(_8) yields _7, reborrowed mutably
    // into _6 for push. bb9[1] Deref::deref(_19) yields _18, then
    // bb10[0] reborrows shared for len.
    check(
        "c15_07_refcell_borrow_mut",
        &[
            (
                "c@L5:call",
                "push reborrows *c.borrow_mut() mutably.",
                "Mutable reborrow of *c.borrow_mut() for push.",
            ),
            (
                "c@L6:call",
                "len reborrows *c.borrow() immutably.",
                "Immutable reborrow of *c.borrow() for len.",
            ),
        ],
        &["mutable reborrow of deref’s result"],
    );
}

#[test]
fn vector_receipts_recover_the_inner_read_and_final_store() {
    // The two String::from calls in bb1 and bb2 are moved into the
    // array in bb3. The final vector is initialized by bb6[1].
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c8_15_vec_for_by_value", true);
    for i in 0..2 {
        let o = a["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["stmt"] == format!("3#transport:{i}"))
            .unwrap();
        let r = &a["records"][o["proof"].as_u64().unwrap() as usize];
        assert_eq!(r["fact"]["stored"]["read"], "bb3[0]");
        assert_eq!(r["fact"]["stored"]["operand"], i);
        assert_eq!(
            r["fact"]["stored"]["source"]["Produced"]["at"],
            format!("bb{}[1]", i + 1)
        );
        assert_eq!(r["delivery"], "bb6[1]");
        assert_eq!(r["role"], "dot");
    }
}

#[test]
fn checked_result_goes_to_the_success_variant_only() {
    // bb3[4] _5 = copy _3, bb3[5] _6 = AddWithOverflow(copy _5, const 1_i32),
    // Assert on field 1. bb5[0] _4 = move _6.0, bb5[2] _0 = Some(move _4).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c6_03_plus_one", true);
    let (_, record) = transport_record(&side, "3#transport:2");
    assert_eq!(
        record["route"],
        json!(["bb3[4]", "bb3[5]", "bb5[0]", "bb5[2]"])
    );
    assert_eq!(record["label"], "In the Some arm, ");
    assert_eq!(record["fact"]["source"]["name"], "i");
    for k in ["explain", "brief"] {
        let s = record[k].as_str().unwrap();
        assert!(s.contains("sum inside Some") && s.contains("copy of i"));
    }
}
fn transport_record<'a>(side: &'a Value, key: &str) -> (&'a Value, &'a Value) {
    let row = side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["stmt"] == key)
        .unwrap();
    (
        row,
        &side["records"][row["proof"].as_u64().expect(key) as usize],
    )
}

#[test]
fn projected_return_assigns_ownership_to_the_caller() {
    // into_name bb0[0] _0 = move (_1.0: String), then drop(_1), return.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c5_07_method_self_consume", true);
    let (_, read) = transport_record(&side, "6#transport:0");
    let (_, write) = transport_record(&side, "6#transport:1");
    assert_eq!(read["role"], "arrow");
    assert_eq!(write["role"], "dot");
    assert_eq!(write["fact"]["mode"], "Move");
    assert_eq!(
        write["explain"],
        "The caller receives ownership of self.name on return."
    );
}
#[test]
fn distinct_copies_of_a_try_payload_and_a_static() {
    // x = copy _12, _12 = copy ((_3 as Continue).0), _3 = Try::branch.
    // In the second program _1 = copy (*_2) after the static address assignment.
    for (file, a, b, route) in [
        (
            "c9_04_question_option",
            "3#transport:0",
            "3#transport:1",
            json!(["bb2[1]", "bb6[1]", "bb6[2]"]),
        ),
        (
            "x09_static_item",
            "4#transport:0",
            "4#transport:1",
            json!(["bb0[2]", "bb0[3]"]),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, side) = render_with_census(dir.path(), file, true);
        let (_, read) = transport_record(&side, a);
        let (_, write) = transport_record(&side, b);
        assert_ne!(read["id"], write["id"]);
        assert_eq!(write["fact"]["kind"], "Store");
        assert_eq!(write["route"], route);
    }
}
#[test]
fn staged_field_and_early_return_keep_their_receiving_slots() {
    // _4 = String::from, drop(_1.1), _1.1 = move _4.
    // _6 = String::from, _0 = Err(move _6) on the x < 0 leg alone.
    for (file, key, route, name) in [
        (
            "c5_02_struct_field_assign",
            "6#transport:5",
            json!(["bb4[3]", "bb6[0]"]),
            "user1.email",
        ),
        (
            "c9_05_early_err_return",
            "3#transport:1",
            json!(["bb1[2]", "bb2[0]"]),
            "the Err payload of the return value",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, side) = render_with_census(dir.path(), file, true);
        let (_, record) = transport_record(&side, key);
        assert_eq!(record["route"], route);
        assert_eq!(record["fact"]["dest"]["name"], name);
        if name.starts_with("the ") {
            assert_eq!(record["label"], "When x < 0, ");
        }
    }
}
#[test]
fn standalone_format_operand_has_its_own_call_mark() {
    // main produces _6 at bb0[14], borrows it at bb1[2], builds
    // _4.0 at [3], reborrows through the tuple at [9], new_debug at [10].
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "x15_question_in_main_style", true);
    let (_, r) = transport_record(&side, "5#transport:0");
    assert_eq!(r["role"], "fn");
    assert!(r["mark"].as_str().unwrap().starts_with("sum>@L10:fn:call#occ-"));
    assert_eq!(r["fact"]["producer"], "sum");
    assert_eq!(r["route"], json!(["bb1[2]", "bb1[3]", "bb1[9]", "bb1[10]"]));
    assert_eq!(r["fact"]["passed"]["local"], 13);
    assert_eq!(r["fact"]["loan"]["source"]["id"]["local"], 6);
}

#[test]
fn shared_reborrow_under_one_arm_retains_both_physical_sources() {
    // arms(false): _8 = &*_3; _7 = &*_8; added to Choice.
    // Both regions leave on the same normal return from black_box.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_operand_loans_1657", true);
    let (_, first) = transport_record(&side, "17#Borrow@bb2[2]/loan2");
    let (_, second) = transport_record(&side, "17#Borrow@bb2[3]/loan3");
    let (_, end) = transport_record(&side, "17#BorrowEnd@bb3[5]~bb4[0]/loan3");
    assert_eq!(first["mark"], second["mark"]);
    assert_eq!(
        first["fact"]["loan"]["source"],
        second["fact"]["loan"]["via"]["base"]
    );
    assert_eq!(second["fact"]["loan"]["source"]["id"]["local"], 8);
    assert_eq!(second["label"], "In the else branch, ");
    assert_eq!(end["fact"]["loan"]["issue"], "bb2[3]");
    assert_eq!(end["fact"]["possible"]["present"], "bb2[7]");
    assert_eq!(end["fact"]["possible"]["absent"], "bb1[4]");
}

#[test]
fn folded_caller_field_reads_keep_both_successors() {
    // select: _0 = copy ((*_1).0) or copy ((*_1).1).
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "borrow_wording_review_1909", true);
    let (left, a) = transport_record(&side, "19#BorrowEnd@bb1[0]~bb1[1]/loan0:caller");
    let (right, b) = transport_record(&side, "19#BorrowEnd@bb2[0]~bb2[1]/loan0:caller");
    assert_eq!(left["role"], "CallerBoundary");
    assert_eq!(right["role"], "CallerBoundary");
    assert_ne!(a["id"], b["id"]);
    assert_eq!(a["mark"], b["mark"]);
    assert_eq!(a["label"], "When flag is true, ");
    assert_eq!(b["label"], "In the else branch, ");
}

#[test]
fn replacement_does_not_extend_the_incoming_parameter() {
    // regions: _3 borrows (*_1).left. bb2[0] writes *_3.
    // The reference used to write right after bb2[3] comes from _2.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "p4_reference_segments", true);
    let (row, r) = transport_record(&side, "6#BorrowEnd@bb2[0]~bb2[1]/loan2:caller");
    assert_eq!(row["role"], "CallerBoundary");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("originally passed as r"));
    assert!(!r["explain"].as_str().unwrap().contains("loan ends"));
}

#[test]
fn unnamed_argument_arrival_and_wildcard_are_independent() {
    // f(_: String, (_, _): (String, String)). Only argument 1
    // has PatKind::Wild. Parameter 2 has a tuple pattern.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "unbound_param_drop_1243", true);
    let (arrival, r) = transport_record(&side, "6#param:(parameter 1)");
    let (wild, w) = transport_record(&side, "6#wild:1");
    let (_, tuple) = transport_record(&side, "6#param:(parameter 2)");
    assert_eq!(arrival["member"], 0);
    assert_eq!(wild["member"], 1);
    assert_eq!(r["id"], w["id"]);
    assert_eq!(r["fact"]["wild"], true);
    assert_eq!(tuple["fact"]["wild"], false);
    assert!(w["explain"].as_str().unwrap().contains("binds no name"));
}

#[test]
fn columnless_calls_and_cleanup_get_distinct_occurrences() {
    // main first builds two Strings (_2 and _3) for tuple_chain.
    // Inside tuple_chain, _3.0 moved to _6. Drop(_3) runs in
    // bb11 or bb13; runtime MIR retains _3.1.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "edition2024/tuple_let_chain_971", true);
    let (_, a) = transport_record(&side, "8#Init@bb0[2]~bb1[0]/result");
    let (_, b) = transport_record(&side, "8#Init@bb1[1]~bb2[0]/result");
    let (_, c) = transport_record(&side, "3#TempDrop@bb13[1]/_3");
    let (_, d) = transport_record(&side, "3#TempDrop@bb11[0]/_3");
    assert_ne!(a["id"], b["id"]);
    assert_ne!(c["id"], d["id"]);
    assert_ne!(c["label"], d["label"]);
    assert!(c["explain"].as_str().unwrap().contains("first field"));
    let doc = Document::parse(&svg).unwrap();
    assert!(doc
        .descendants()
        .filter(|n| n
            .attribute("data-rv-id")
            .is_some_and(|v| v.contains("#extra-")))
        .all(|n| n.attribute("data-rv-proofs").is_some()
            && n.attribute(replay::TEXT).is_some_and(|t| !t.is_empty())));
}

#[test]
fn sibling_loop_bindings_have_distinct_loans() {
    // _18 is the Some payload of _13 in the first for loop.
    // The second for loop uses a different next result and r local.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_iterator_controls_agg7", true);
    let (_, first) = transport_record(&side, "16#Borrow@bb7[7]/loan4");
    let (_, second) = transport_record(&side, "16#Borrow@bb20[7]/loan9");
    assert_eq!(first["fact"]["loan"]["source"]["id"]["local"], 18);
    assert_ne!(
        first["fact"]["loan"]["source"]["id"],
        second["fact"]["loan"]["source"]["id"]
    );
    assert_ne!(first["mark"], second["mark"]);
    assert!(!second["explain"]
        .as_str()
        .unwrap()
        .contains("no item arrives and an item arrives"));
}

#[test]
fn nested_field_and_array_pattern_operands_come_from_the_caller() {
    // _2 = copy ((_1.0: In).1), _3 = move _1[1..3].
    for (file, key, part) in [
        (
            "pattern_fixes_1169_1181_1177",
            "22#Init@bb0[1]/_2",
            "inner.n",
        ),
        (
            "shapes/cr_n17_slice_rest",
            "6#Init@bb0[3]/_3",
            "elements 1..3",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, side) = render_with_census(dir.path(), file, true);
        let (_, r) = transport_record(&side, key);
        assert_eq!(r["fact"]["part"]["field"], part);
        assert_eq!(r["fact"]["part"]["arg"], 1);
    }
}

#[test]
fn ref_patterns_borrow_an_owned_argument_slot() {
    // fn two(ref a: String, ref b: Vec<i32>): _1 and _2
    // arrive by value. a and b are new locals holding references.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "param_ref_value_column", true);
    for i in [1, 2] {
        let (_, r) = transport_record(&side, &format!("3#param:(parameter {i})"));
        assert_eq!(r["fact"]["dest"]["ty"], "Value");
        assert_eq!(r["fact"]["dest"]["id"]["local"], i);
        assert_eq!(r["fact"]["wild"], false);
    }
}

#[test]
fn capture_and_fnmut_write_belong_to_different_bodies() {
    // _7 = &mut _2; _6 = Closure { num_sort_operations: move _7 }.
    // The closure writes (*((*_1).0)) at bb1[0] on success of AddWithOverflow.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "c13_11_sort_by_key_fnmut", true);
    let (_, r) = transport_record(&side, "3#Borrow@bb0[14]/loan1");
    assert_eq!(r["fact"]["usage"]["Environment"]["field"], 0);
    assert_eq!(r["fact"]["usage"]["Environment"]["kind"], "FnMut");
    let body = r["fact"]["usage"]["Environment"]["owner"].clone();
    let w = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["body"] == body
                && r["witness"] == "Point(At(bb1[0]))"
                && r["fact"]["kind"] == "WriteThrough"
        })
        .unwrap();
    assert_eq!(w["fact"]["closure"], json!([0, "num_sort_operations"]));
    for k in ["explain", "brief"] {
        assert!(w[k].as_str().unwrap().contains("FnMut"));
    }
}

#[test]
fn aggregate_activation_and_component_receipt_keep_their_own_slots() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_operand_loans_1657", true);
    let (row, r) = transport_record(&side, "17#Borrow@bb1[1]/loan1");
    assert_eq!(row["role"], "Reservation");
    assert_eq!(r["fact"]["aggregate"], json!(["bb1[2]", 0]));
    assert_eq!(r["fact"]["loan"]["source"]["id"]["local"], 3);
    let (_, side) = render_with_census(dir.path(), "aggregate_hold_end_1941", true);
    let (_, r) = transport_record(&side, "4#transport:2");
    assert_eq!(r["delivery"], "bb2[8]");
    assert!(r["explain"].as_str().unwrap().contains("items[0]"));
}

#[test]
fn the_move_precedes_the_test_the_pattern_receipt_follows_it() {
    // The discriminant is tested in bb2, after c moved. bb6[1]
    // selects ((_3 as Some).0), packed at bb1[5].
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "anonymous_copy_source", true);
    let (left, m) = transport_record(&side, "3#transport:0");
    let (right, w) = transport_record(&side, "3#transport:3");
    assert_ne!(left["proof"], right["proof"]);
    assert_eq!(m["witness"], "Point(At(bb1[4]))");
    assert!(m["arm"].is_null());
    assert_eq!(m["delivery"], "bb6[1]");
    assert_eq!(w["witness"], "Point(At(bb6[1]))");
    assert_eq!(
        w["fact"]["delivery"]["definitions"],
        json!(["bb1[5]", "bb1[4]"])
    );
    // The receipt repeats the selecting condition on its own clause.
    // It and the original heading still name the same physical arm.
    assert!(w["scope_anchor"].is_null());
    let heading = side["records"].as_array().unwrap().iter().find(|p|
        p["mark"]==w["mark"] && p["fact"]["kind"]=="Store" && p["witness"]=="Point(At(bb6[1]))").unwrap();
    assert_ne!(heading["id"], w["id"]);
    assert_eq!(w["explain"],"In the Some arm, x receives the value moved from c.");
    assert_eq!(w["brief"],"In the Some arm, store the value moved from c in x.");
    assert_eq!(heading["mark"], w["mark"]);
    assert_eq!(heading["arm"], w["arm"]);
    assert!(!w["arm"].is_null());
    assert!(heading["explain"].as_str().unwrap().contains("Some"));
    assert!(heading["brief"].as_str().unwrap().contains("Some"));
}

#[test]
fn selected_definitions_do_not_exchange_inputs_after_the_merge() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "conditional_literal_part_1256", true);
    let (_, a) = transport_record(&side, "8#transport:2");
    let (_, b) = transport_record(&side, "8#transport:3");
    assert_eq!(a["mark"], b["mark"]);
    for (r, source, def, choice) in [(a, 2, "bb3[0]", true), (b, 3, "bb4[0]", false)] {
        let d = &r["fact"]["delivery"];
        assert_eq!(r["delivery"], "bb5[1]");
        assert_eq!(d["selection"], json!([def]));
        assert_eq!(d["origin"]["Binding"]["place"]["id"]["local"], source);
        assert_eq!(r["cue"]["Boolean"]["value"], choice);
        assert_eq!(d["destination"]["Binding"]["dest"]["name"], "_t.0");
    }
}

#[test]
fn whole_moves_carry_copy_fields_without_copying_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_hold_end_1941", true);
    let (_, r) = transport_record(&side, "11#transport:4");
    let d = &r["fact"]["delivery"];
    assert_eq!(d["input"], json!({"local":3,"projection":[]}));
    assert_eq!(
        d["parcel"]["Carried"]["from"],
        json!({"local":3,"projection":[{"field":0}]})
    );
    assert_eq!(d["destination"]["Binding"]["dest"]["name"], "copy.first");
    assert_eq!(d["mode"], "Move");
    assert!(!r["explain"].as_str().unwrap().contains("a copy"));
}

#[test]
fn two_calls_borrowed_whole_and_by_field_are_not_interchangeable() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "borrow_call_result_no_drop_1155", true);
    let (_, a) = transport_record(&side, "12#transport:0");
    let (_, b) = transport_record(&side, "12#transport:1");
    let a = &a["fact"]["delivery"];
    let b = &b["fact"]["delivery"];
    assert_eq!(a["parcel"]["Contents"]["via"], json!(["bb3[3]"]));
    assert_eq!(a["origin"]["Call"]["producer"], "bb3[3]");
    assert_eq!(b["parcel"]["Contents"]["via"], json!(["bb4[4]"]));
    assert_eq!(
        b["origin"]["Projection"]["part"]["id"],
        json!({"local":9,"projection":[{"field":0}]})
    );
}

#[test]
fn reborrow_in_a_boxed_array_outlives_the_inner_binding() {
    // _15 = &mut (*_12) at bb8[1]. The boxed array gets operand
    // zero. StorageDead(_12) kills bw4, but '?18 continues past it.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "assign_block_reborrow_1486", true);
    let (_, r) = transport_record(&side, "3#transport:1");
    let d = &r["fact"]["delivery"];
    assert_eq!(d["parcel"]["Vector"]["index"], 0);
    assert_eq!(d["origin"]["Borrow"]["issue"], "bb8[1]");
    assert_eq!(d["input"], json!({"local":12,"projection":["deref"]}));
    let (_, end) = transport_record(&side, "3#BorrowEnd@bb10[1]~bb10[2]/loan4");
    assert_eq!(end["fact"]["link"]["base"]["name"], "r");
    assert!(end["explain"]
        .as_str()
        .unwrap()
        .contains("lifetime continues"));
}

#[test]
fn caller_reference_in_array_is_not_a_local_loan() {
    // _3 = move _1; _2 = [move _3]; _5 = &mut (*_2[_6]).
    // The incoming reference is needed at the call through _5.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "array_elem_mut_ref_1319", true);
    let (o, r) = transport_record(&side, "5#BorrowEnd@bb1[1]~bb2[0]/loan1:caller");
    assert_eq!(o["role"], "CallerBoundary");
    assert_eq!(r["fact"]["holder"]["name"], "r");
    assert_eq!(r["fact"]["boundary"]["Demand"]["during"], true);
    assert!(!r["explain"].as_str().unwrap().contains("borrow ends"));
}

#[test]
fn closure_reservation_does_not_replace_the_capture() {
    // _3 in the environment is built at bb1[3] in the parent.
    // The child reserves at bb0[1] for push, then returns at bb1.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "closure_capture_arm_tail_1523", true);
    let (_, outer) = transport_record(&side, "3#Borrow@bb1[2]/loan0");
    let (o, child) = transport_record(&side, "4#Borrow@bb0[1]/loan0");
    assert_ne!(child["node"], outer["node"]);
    assert_eq!(outer["fact"]["kind"], "Borrow");
    assert_eq!(o["role"], "Reservation");
    assert_eq!(child["fact"]["kind"], "Reserve");
    assert_eq!(child["label"], "Inside the closure, ");
}

#[test]
fn receipt_reverses_both_tuple_construction_and_field_read() {
    // _46 = pair(); _45 = move _46.0; _44 = (0,move _45);
    // _43 = move _44.1. Two actual receipts, not two reads of _46.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "rv3_call_result_projections", true);
    let lookup = |i| {
        let o = side["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["result_arrow"] == json!([9, i]))
            .unwrap();
        &side["records"][o["proof"].as_u64().unwrap() as usize]
    };
    let dest = lookup(3);
    let tuple = lookup(4);
    assert_eq!(tuple["route"], json!(["bb18[4]", "bb19[0]", "bb19[1]"]));
    assert_eq!(
        dest["route"],
        json!(["bb18[4]", "bb19[0]", "bb19[1]", "bb20[3]"])
    );
    assert_eq!(
        tuple["fact"]["dest"]["id"],
        json!({"local":44,"projection":[{"field":1}]})
    );
    assert_eq!(dest["fact"]["dest"]["id"]["local"], 43);
    assert_eq!(
        dest["fact"]["via"]["Portion"]["source"]["id"],
        json!({"local":46,"projection":[{"field":0}]})
    );
}

#[test]
fn implicit_reborrow_is_the_receiver_operand() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "edition2024/if_let_chain_else_reads", true);
    let (_, r) = transport_record(&side, "3#Init@bb5[7]~bb6[0]/result");
    assert_eq!(r["route"], json!(["bb5[7]", "bb6[0]", "bb6[2]"]));
    assert_eq!(r["fact"]["receiver"], "contains");
    assert_eq!(
        r["fact"]["mode"]["Lent"],
        json!({"deref":true,"kind":"Shared"})
    );
    assert_eq!(r["fact"]["passed"]["local"], 11);
}

#[test]
fn borrowed_parameter_slot_has_two_dereferences() {
    // _4 = &_2, then _3 = &(**_4). Preserve both physical selectors.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "borrow_into_element", true);
    let (_, r) = transport_record(&side, "6#Borrow@bb0[3]/loan3");
    assert_eq!(
        r["fact"]["loan"]["source"]["id"],
        json!({"local":4,"projection":["deref","deref"]})
    );
    assert!(r["explain"].as_str().unwrap().contains("behind y"));
}

#[test]
fn each_possible_loan_crosses_its_own_join() {
    // bb6 assigns from b. bb7 copies _4. Another diamond at bb12
    // can overwrite both before bb20's true successor.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "assign_branch_keeps_ref_1430", true);
    let (_, a) = transport_record(&side, "3#BorrowEnd@bb20[2]~bb21[0]/loan0");
    let (_, b) = transport_record(&side, "3#BorrowEnd@bb20[2]~bb21[0]/loan2");
    assert_eq!(a["fact"]["possible"]["join"], "bb8[0]");
    assert_eq!(a["fact"]["possible"]["present"], "bb7[3]");
    assert_eq!(b["fact"]["possible"]["present"], "bb6[6]");
    assert_eq!(a["fact"]["loan"]["issue"], "bb3[2]");
}

#[test]
fn repointing_the_cons_cursor_preserves_the_outlives_constraint() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "cons_walks_2026", true);
    let (_, r) = transport_record(&side, "10#BorrowEnd@bb5[3]~bb5[4]/loan1");
    assert_eq!(r["fact"]["link"]["base"]["id"]["local"], 2);
    assert_eq!(r["fact"]["loan"]["issue"], "bb4[3]");
    assert!(r["brief"].as_str().unwrap().contains("lifetime continues"));
}

#[test]
fn cleanup_is_selected_by_the_err_successor() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "exit_continue_in_match", true);
    let (_, r) = transport_record(&side, "4#TempDrop@bb14[0]~bb14[0]^bb5[3]/_6");
    assert_eq!(r["fact"]["leg"], json!([14, 0]));
    assert_eq!(r["fact"]["exit"], json!([5, 3]));
    assert_eq!(r["arm"], "bb5[3] -> bb14[0]");
    assert_eq!(r["label"], "When Rust matches Err, ");
}

#[test]
fn lowered_drop_flags_distinguish_array_elements() {
    // In runtime MIR independent bools _12 and _13 select
    // drop(_2[1 of 2]) and drop(_2[0 of 2]), respectively.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "d2_projected_drop_outcomes", true);
    let (_, a) = transport_record(&side, "16#Drop@bb9[1]/_2[0]");
    let (_, b) = transport_record(&side, "16#Drop@bb9[1]/_2[1]");
    assert_eq!(a["fact"]["how"], "Flag");
    assert_eq!(b["fact"]["how"], "Flag");
    assert_ne!(a["fact"]["tests"], b["fact"]["tests"]);
    assert_eq!(
        b["fact"]["retained"]["projection"][0]["constant_index"]["offset"],
        1
    );
    assert_eq!(
        a["fact"]["retained"]["projection"][0]["constant_index"]["offset"],
        0
    );
}

#[test]
fn replacement_drops_only_the_retained_box_field() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "box_payload_reassign_893", true);
    let (_, r) = transport_record(&side, "7#Drop@bb43[1]/(*_63).1");
    assert_eq!(
        r["fact"]["retained"],
        json!({"local":63,"projection":["deref",{"field":1}]})
    );
    assert_eq!(r["fact"]["how"], "Whole");
    assert_eq!(r["fact"]["place"]["name"], "bp.b");
}

#[test]
fn variant_inside_temporary_has_an_independent_field_flag() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "ctor_scrutinee_807", true);
    let (_, r) = transport_record(&side, "15#TempDrop@bb9[0]/_3");
    assert_eq!(r["fact"]["how"], "ConditionalParts");
    assert_eq!(
        r["fact"]["retained"]["projection"],
        json!([{"field":0},{"downcast":1},{"field":0}])
    );
    assert_eq!(r["fact"]["flag"], true);
}

#[test]
fn hidden_callee_parameter_drop_is_bound_to_its_call() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "cond_with_closure", true);
    let (_, r) = transport_record(&side, "3#Drop@bb0[1]/_1");
    assert_eq!(r["fact"]["frame"], "consume");
    assert_eq!(r["fact"]["visit"], json!([4, [4, 3]]));
    assert_eq!(r["fact"]["place"]["name"], "parameter 1");
}

#[test]
fn the_call_says_what_a_finished_future_drops() {
    // MIR of get's coroutine (body 5): _3 is s, dropped at bb1[1], before
    // the return. Its body isn't drawn, so the call that makes the future
    // is the only place that says it.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "approx_async_135", true);
    let records=side["records"].as_array().unwrap();
    assert!(records.iter().all(|p|p["body"]!=5));
    let mut receipts=records.iter().filter(|p|p["completion"]["fact"]["future"].is_array());
    let receipt=receipts.next().expect("future creation states the condition, with the distinct poll proof");
    assert!(receipts.next().is_none());
    assert_eq!(receipt["fact"]["kind"],"Store");
    assert_eq!(receipt["body"],7);
    assert_eq!(receipt["witness"],"Point(AfterNormal(bb1[4]))");
    let r=&receipt["completion"];
    assert_eq!(r["fact"]["place"]["id"],json!({"local":3,"projection":[]}));
    assert_eq!(r["body"],5);
    assert_eq!(r["witness"],"Point(At(bb1[1]))");
    assert_eq!(r["fact"]["frame"], "get’s future");
    assert!(r["fact"]["visit"].is_null());
    assert_eq!(r["fact"]["operation"]["retained"]["local"], 3);
    assert_eq!(r["fact"]["future"],json!([7,[1,4],{"local":2,"projection":[]},1]));
    assert_eq!(receipt["mark"],"fut@L15:dot:acquire");
    assert_eq!(receipt["explain"],"fut now holds get’s future. If it runs to completion, it drops the value passed as s.");
}

#[test]
fn two_incoming_switches_select_the_same_else_arm() {
    // bb1 branches directly to bb8 on false. The comparison
    // in bb3 can independently enter bb8 through bb7.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "guard_arm_pairing_row_1441", true);
    for id in ["6#transport:1", "6#transport:3"] {
        let (_, r) = transport_record(&side, id);
        assert_eq!(
            r["cue"]["Frontier"]["edges"],
            json!([["bb1[4]", "bb8[0]"], ["bb3[2]", "bb7[0]"]])
        );
        assert_eq!(r["label"], "In the else arm, ");
    }
    let (_, r) = transport_record(&side, "3#transport:0");
    assert_eq!(r["label"], "In the _ arm, ");
}

#[test]
fn or_pattern_keeps_distinct_binding_operands() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "or_pattern_join_review", true);
    for (id, at, field) in [
        ("3#transport:0", "bb1[1]", 2),
        ("3#transport:2", "bb4[1]", 1),
    ] {
        let (_, r) = transport_record(&side, id);
        let d = &r["fact"]["delivery"];
        assert_eq!(d["or_pattern"], at);
        assert_eq!(d["input"]["projection"], json!([{"field":field}]));
    }
}

#[test]
fn joined_tuple_bindings_select_the_actual_reference() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "branch_destructure_lenders_1405", true);
    for (id, flag, from) in [
        ("6#transport:0", true, "t1"),
        ("6#transport:1", false, "t2"),
    ] {
        let (_, r) = transport_record(&side, id);
        assert_eq!(r["cue"]["Boolean"]["value"], flag);
        assert_eq!(
            r["fact"]["delivery"]["origin"]["Borrow"]["source"]["name"],
            from
        );
        assert_eq!(r["delivery"], "bb16[3]");
    }
}

#[test]
fn activation_precedes_the_final_for_let_read() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_operand_loans_1657", true);
    let (_, r) = transport_record(&side, "17#transport:0");
    assert_eq!(r["route"], json!(["bb1[1]", "bb1[2]"]));
    assert_eq!(r["fact"]["delivery"]["binding_read"], "bb3[1]");
    assert_eq!(r["fact"]["delivery"]["origin"]["Borrow"]["kind"], "Mutable");
}

#[test]
fn two_question_marks_prepare_before_the_call() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "known_bugs/1736_try_call_arguments", true);
    let (_, first) = transport_record(&side, "4#try:Copy@bb8[2]/_24");
    let (_, arrival) = transport_record(&side, "4#try:Copy@bb14[4]~bb17[0]/op0");
    assert_eq!(first["label"], "When ? succeeds, ");
    assert_eq!(arrival["label"], "After two ? operations succeed, ");
    assert_eq!(first["fact"]["delivery"]["source_side"], true);
    assert_eq!(arrival["fact"]["delivery"]["source_side"], false);
    assert_eq!(arrival["fact"]["delivery"]["input"]["local"], 24);
    assert_eq!(
        arrival["fact"]["delivery"]["destination"]["Argument"]["slot"],
        0
    );
    let (_, other) = transport_record(&side, "4#try:Copy@bb14[4]~bb17[0]/op1");
    assert_eq!(other["fact"]["delivery"]["input"]["local"], 32);
}

#[test]
fn destructuring_a_pair_of_mutable_references_reborrows_each() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "borrow_end_nll", true);
    for (id, field, via, last) in [
        ("10#transport:0", "bb2[18]", "bb2[23]", "bb2[24]"),
        ("10#transport:1", "bb2[20]", "bb2[27]", "bb2[28]"),
    ] {
        let (_, r) = transport_record(&side, id);
        assert_eq!(r["fact"]["delivery"]["reborrow"], via);
        assert_eq!(r["route"][2], field);
        assert_eq!(r["delivery"], last);
    }
}

#[test]
fn projected_loop_item_comes_from_the_some_edge() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_iterator_controls_agg7", true);
    let (_, r) = transport_record(&side, "14#transport:1");
    assert_eq!(
        r["fact"]["delivery"]["input"]["projection"],
        json!([{"downcast":1},{"field":0},{"field":0}])
    );
    assert_eq!(r["route"], json!(["bb3[6]", "bb7[1]"]));
}

#[test]
fn both_references_to_the_static_share_one_address() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "aggregate_hold_end_1941", true);
    let (_, r) = transport_record(&side, "23#transport:0");
    assert_eq!(r["route"], json!(["bb0[2]", "bb0[3]", "bb0[4]"]));
    assert_eq!(
        r["fact"]["delivery"]["parcel"]["Static"]["item"],
        "opaque_reborrow::EMPTY"
    );
    assert!(!r["evidence"].as_str().unwrap().contains("alloc"));
}

#[test]
fn trait_object_unsizing_keeps_the_box_owner() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "box_dyn", true);
    let (_, r) = transport_record(&side, "4#transport:0");
    assert_eq!(r["route"], json!(["bb1[0]", "bb2[0]"]));
    assert_eq!(r["fact"]["delivery"]["parcel"]["Cast"]["boxed"], true);
    assert_eq!(r["fact"]["delivery"]["mode"], "Move");
}

#[test]
fn returned_reference_is_reborrowed_into_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "alias_d_capture", true);
    let (_, r) = transport_record(&side, "8#transport:6");
    assert_eq!(r["route"], json!(["bb4[13]", "bb5[0]", "bb5[3]"]));
    assert_eq!(r["fact"]["delivery"]["reborrow"], "bb5[0]");
    assert_eq!(
        r["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"],
        "h.r"
    );
}

#[test]
fn format_argument_tracks_the_temporary_call_output() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "arrow_heads_1316", true);
    let (_, r) = transport_record(&side, "14#transport:1");
    assert_eq!(r["route"], json!(["bb8[2]", "bb8[3]", "bb8[9]", "bb8[10]"]));
    assert_eq!(
        r["fact"]["delivery"]["parcel"]["Formatting"]["proof"]["mac"],
        "println"
    );
}

#[test]
fn closure_receiver_activation_is_at_argument_construction() {
    // _7 = &mut _1. The argument reborrow _6 = &mut *_7 is
    // activated by _5 = (move _6,), before Fn::call(_4,_5).
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "closure_call_mutref_arg", true);
    let (_, input) = transport_record(&a, "3#transport:1");
    let (_, reserve) = transport_record(&a, "3#transport:2");
    assert_eq!(input["fact"]["delivery"]["read"], "bb1[10]");
    assert_eq!(
        reserve["fact"]["delivery"]["parcel"]["Invocation"]["reservation"],
        "bb1[11]"
    );
    assert_eq!(
        reserve["route"],
        json!(["bb1[10]", "bb1[11]", "bb1[12]", "bb1[13]"])
    );
    assert_eq!(reserve["explain"],"Rust reborrows s mutably for argument 1 of the closure.");
    assert_eq!(reserve["brief"],"Mutable reborrow of s for argument 1 of the closure.");
}

#[test]
fn array_index_and_tag_and_nested_product_select_their_own_legs() {
    // _57[0 of 1], ((_76 as Some).0) after the tag test, then
    // _95 = copy (_97.0) after the pack of Some into (_99,1).
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "branch_destructure_lenders_1405", true);
    for (k, key, name) in [
        ("6#transport:2", "bb26[2]", "u1"),
        ("6#transport:4", "bb33[2]", "w1"),
        ("6#transport:6", "bb44[5]", "h1"),
    ] {
        let (_, r) = transport_record(&a, k);
        let d = &r["fact"]["delivery"];
        assert_eq!(d["selection"][0], key);
        assert_eq!(d["origin"]["Borrow"]["source"]["name"], name);
        assert!(r["cue"].is_object());
    }
}

#[test]
fn destructuring_assignment_reaches_the_correct_old_value() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "destructuring_assign_block_1253", true);
    // s and t move into different operands, then _7 receives the
    // selected .0 field. _15 survives the drop of x and replaces it.
    for (key, pack, name) in [
        ("3#transport:2", "bb4[2]", "s"),
        ("3#transport:3", "bb6[5]", "t"),
    ] {
        let (_, r) = transport_record(&a, key);
        assert_eq!(r["route"][1], pack);
        assert_eq!(r["route"][4], "bb10[0]");
        assert_eq!(
            r["fact"]["delivery"]["origin"]["Binding"]["place"]["name"],
            name
        );
    }
}

#[test]
fn vector_element_follows_the_outer_field_as_well() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "adapter_loops_on_mut_1066", true);
    // Two { a: move _2, b: move _5, n: const 0_i32 } at bb6[1].
    for (k, at, name) in [
        ("14#transport:3", "bb2[1]", "t.a[0]"),
        ("14#transport:5", "bb5[1]", "t.b[0]"),
    ] {
        let (_, r) = transport_record(&a, k);
        assert_eq!(r["route"][2], at);
        assert_eq!(r["route"][3], "bb6[1]");
        assert_eq!(
            r["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"],
            name
        );
    }
}

#[test]
fn second_yielded_field_does_not_inherit_the_first_borrow() {
    // Shared views of ((*((_11 as Some).0)).0) and .1 differ in
    // their last projection and the region variables '?7 and '?9.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "borrow_end_nll_loop", true);
    for (key, region, take) in [
        ("4#transport:7", 7, "bb10[1]"),
        ("4#transport:8", 9, "bb10[3]"),
    ] {
        let (_, r) = transport_record(&a, key);
        assert_eq!(r["route"], json!(["bb6[6]", take]));
        assert_eq!(
            r["fact"]["delivery"]["parcel"]["YieldLoan"]["region"],
            region
        );
    }
}

#[test]
fn common_replacement_is_after_the_join() {
    // bb8 and bb9 go to bb10. Neither arm controls the later
    // Box::new at bb11, or its store into j after drop(_2).
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "box_rebox_branch_1220", true);
    let (_, r) = transport_record(&a, "6#transport:4");
    assert_eq!(r["route"], json!(["bb11[0]", "bb13[0]"]));
    assert_eq!(r["cue"]["AfterJoin"]["join"], "bb10[0]");
}

#[test]
fn checked_sum_uses_the_second_operand_and_the_success_edge() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "bkfix3_review", true);
    // _13 = AddWithOverflow(copy _10,copy _12). The assertion
    // tests .1. Only bb4 reads .0 as the result.
    let (_, r) = transport_record(&a, "12#transport:0");
    assert_eq!(r["route"], json!(["bb3[8]", "bb3[9]", "bb3[10]", "bb4[0]"]));
    assert_eq!(
        r["fact"]["delivery"]["parcel"]["Calculation"]["input_slot"],
        1
    );
    assert!(r["explain"].as_str().unwrap().contains("copy of b"));
}

#[test]
fn static_matrix_copy_and_return_preserve_both_indices() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "return_nested_place", true);
    // _1 = address of GRID, _2 = const 1, _4 = const 0,
    // _0 = copy (*_1)[_2][_4] after both bounds checks.
    for key in ["29#transport:0", "29#transport:1"] {
        let (_, r) = transport_record(&a, key);
        assert_eq!(r["route"], json!(["bb0[1]", "bb0[3]", "bb1[1]", "bb2[0]"]));
        assert!(r["explain"].as_str().unwrap().contains("GRID[1][0]"));
        assert!(!r["evidence"].as_str().unwrap().contains("alloc"));
    }
}

#[test]
fn writer_reservation_and_activation_use_different_witnesses() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "derive_debug", true);
    // bb0[1] borrows *_2. write_fmt(move _3,move _4) consumes
    // the receiver only after the arguments have been formatted.
    let (_, r) = transport_record(&a, "7#transport:0");
    assert_eq!(
        r["fact"]["delivery"]["parcel"]["Writer"]["activation"],
        "bb3[4]"
    );
    assert_eq!(r["fact"]["delivery"]["read"], "bb0[1]");
    let (_, r) = transport_record(&a, "7#transport:3");
    assert_eq!(r["fact"]["delivery"]["read"], "bb3[4]");
}

#[test]
fn conditional_failure_input_is_not_an_unconditional_comparison() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "holder_occupancy_q_occ", true);
    // Comparison input 1 is reused as argument 2 (zero based)
    // of the diverging call on the zero leg of bb11's switch.
    for (k, fail, slot) in [("5#transport:2", false, 1), ("5#transport:3", true, 2)] {
        let r=if fail {
            let row=a["obligations"].as_array().unwrap().iter().find(|o|o["stmt"]==k).unwrap();
            assert!(row["proof"].is_null());
            assert_eq!(row["c1"]["call"],"bb13[18]");
            a["internal"].as_array().unwrap().iter().find(|r|r["body"]==5 &&
                r["fact"]["delivery"]["parcel"]["Assertion"]["failure"]==true &&
                r["fact"]["delivery"]["destination"]["Argument"]["slot"]==slot).unwrap()
        }else{transport_record(&a,k).1};
        let d = &r["fact"]["delivery"];
        assert_eq!(d["parcel"]["Assertion"]["failure"], fail);
        assert_eq!(d["destination"]["Argument"]["slot"], slot);
        assert_eq!(r["route"][5], "bb10[19]");
        if fail {
            assert_eq!(r["route"][9], "bb13[18]")
        }
    }
}

#[test]
fn residual_exit_distinguishes_preparation_from_assignment() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "staged_residual_drop_1911", true);
    let (_, p) = transport_record(&a, "6#transport:0");
    let (_, q) = transport_record(&a, "6#transport:3");
    // bb0[4] moves left. The final assignment is after the
    // Continue test, at bb7[4], and absent on residual return.
    assert_eq!(
        p["fact"]["delivery"]["parcel"]["Pending"]["store"],
        "bb7[4]"
    );
    assert_eq!(p["fact"]["delivery"]["read"], "bb0[4]");
    assert_eq!(q["fact"]["delivery"]["read"], "bb0[5]");
    assert!(q["explain"].as_str().unwrap().contains("When ? succeeds"));
}

#[test]
fn a_named_constant_of_reference_type_is_still_a_constant() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "ref_static_lender", true);
    let (_, r) = transport_record(&a, "7#transport:3");
    assert_eq!(r["route"], json!(["bb0[26]"]));
    assert_eq!(r["fact"]["delivery"]["parcel"]["Constant"]["item"], "NAME");
}

#[test]
fn the_second_deref_of_a_box_does_not_borrow_the_box_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "box_deref_reborrow_holders", true);
    // _4 = &mut _1, _3 = &mut (*(*_4)), _2 = (0, move _3).
    let (_, r) = transport_record(&a, "11#transport:1");
    assert_eq!(r["route"], json!(["bb1[4]", "bb1[5]", "bb1[6]"]));
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("mutable reference to *e"));
    let (_, r) = transport_record(&a, "7#transport:0");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("immutable reference to *b"));
}

#[test]
fn disjoint_mutable_views_of_one_yielded_reference() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "for_tuple_pattern_borrow", true);
    let (_, r) = transport_record(&a, "3#transport:18");
    assert_eq!(r["route"], json!(["bb30[6]", "bb34[3]"]));
    assert_eq!(r["fact"]["delivery"]["parcel"]["YieldLoan"]["region"], 42);
    assert!(r["explain"].as_str().unwrap().contains("the second field"));
}

#[test]
fn copied_function_pointer_produces_the_second_array_element() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "rv3_temporary_review", true);
    let (_, r) = transport_record(&a, "38#transport:1");
    assert_eq!(r["route"], json!(["bb1[3]", "bb2[1]"]));
    assert_eq!(r["fact"]["delivery"]["origin"]["Call"]["callee"], "f");
}

#[test]
fn reassignment_does_not_end_the_lifetime_in_the_other_holder() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "reborrow_outlives_repoint_1182", true);
    let (_, r) = transport_record(&side, "9#BorrowEnd@bb8[4]~bb9[0]/loan1");
    assert_eq!(r["fact"]["kind"], "Duration");
    assert_eq!(r["fact"]["loan"]["issue"], "bb2[5]");
    assert_eq!(r["fact"]["holder"]["name"], "kept");
    assert!(r["fact"]["states"].as_u64().unwrap() > 0);
    for k in ["explain", "brief"] {
        let text = r[k].as_str().unwrap();
        assert!(text.contains("kept") && !text.contains("*w") && !text.contains("possible"));
    }
}

#[test]
fn unused_coholder_and_loan_exit_have_distinct_proofs() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "reborrow_chain_ends_1415", true);
    let rows: Vec<_> = side["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["stmt"] == "3#BorrowEnd@bb0[5]~bb0[6]/loan0")
        .collect();
    assert_eq!(rows.len(), 2);
    let holder = &side["records"][rows[0]["proof"].as_u64().unwrap() as usize];
    let end = &side["records"][rows[1]["proof"].as_u64().unwrap() as usize];
    assert_ne!(holder["id"], end["id"]);
    assert_eq!(holder["fact"]["link"]["holder"]["name"], "_r2");
    assert_eq!(holder["route"], json!(["bb0[4]", "bb0[5]"]));
    assert_eq!(end["fact"]["loan"]["issue"], "bb0[1]");
    for k in ["explain", "brief"] {
        assert!(holder[k].as_str().unwrap().contains("unused"));
    }
}

#[test]
fn try_copy_fallback_requires_return_component_and_original_identity() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "known_bugs/1736_try_call_arguments", true);
    let o = a["obligations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["restored_read"] == "10#Copy@bb4[2]/_9")
        .unwrap();
    assert!(o["stmt"].is_null());
    let r = &a["records"][o["proof"].as_u64().unwrap() as usize];
    assert_eq!(r["fact"]["kind"], "Copy");
    assert_eq!(r["fact"]["source"]["id"]["local"], 9);
    let delivery = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| {
            x["body"] == r["body"] && x["witness"] == r["witness"] && x["fact"]["kind"] == "Handoff"
        })
        .unwrap();
    assert_eq!(
        delivery["route"],
        json!(["bb0[4]", "bb4[1]", "bb4[2]", "bb4[4]"])
    );
    assert_eq!(
        delivery["fact"]["delivery"]["components"][0]["Variant"]["variant_name"],
        "Some"
    );
}

#[test]
fn reassigned_argument_has_two_separate_value_histories() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "rv3_m0_value_identity", true);
    let (_, r) = transport_record(&a, "8#BorrowEnd@bb0[10]~bb1[0]/loan0:caller");
    assert_eq!(r["fact"]["kind"], "CallerBoundary");
    assert_eq!(r["fact"]["holder"]["name"], "r");
    assert!(r["fact"]["boundary"].to_string().contains("bb0[5]"));
    assert!(r["explain"].as_str().unwrap().contains("replacement"));
    assert!(!r["explain"].as_str().unwrap().contains("last direct use"));
}

#[test]
fn early_return_ties_the_loan_to_its_cleanup_route() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "known_bugs/1637_drop_holder_return", true);
    let (_, r) = transport_record(&a, "10#BorrowEnd@bb6[4]~bb9[0]^bb5[4]/loan0");
    assert_eq!(r["fact"]["link"]["exit"], json!([5, 4]));
    assert_eq!(r["route"][0], "bb5[4]");
    assert_eq!(r["route"].as_array().unwrap().last().unwrap(), "bb6[4]");
    assert_eq!(r["witness"], "Edge(bb6[4], bb9[0])");
    assert_eq!(r["label"],"When ? takes the early exit, ");
    assert_eq!(r["explain"],"When ? takes the early exit, the mutable borrow of n2 ends after this step.");
}

#[test]
fn borrow_behind_raw_pointer_has_region_but_no_native_loan() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "rv3_part_loan_arms", true);
    let (_, start) = transport_record(&a, "13#Borrow@bb0[2]/loan2");
    let (_, end) = transport_record(&a, "13#BorrowEnd@bb1[0]~bb1[1]/loan2");
    for x in [start, end] {
        let loan = &x["fact"]["loan"];
        assert_eq!(loan["source"]["name"], "*h.raw");
        assert_eq!(loan["region"], 3);
        assert!(loan["index"].is_null());
        assert_eq!(loan["issue"], "bb0[2]");
    }
}

#[test]
fn debug_macro_returns_original_value_and_carries_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "macro_dbg", true);
    let (_, root) = transport_record(&a, "7#transport:2");
    let (_, field) = transport_record(&a, "7#transport:3");
    assert_eq!(
        field["route"],
        json!(["bb3[17]", "bb3[18]", "bb3[22]", "bb3[25]", "bb6[9]"])
    );
    assert_eq!(root["route"], field["route"]);
    assert!(field["explain"].as_str().unwrap().contains("a.w into b.w"));
    assert!(field["fact"]["delivery"]["parcel"]["Carried"].is_object());
}

#[test]
fn two_selected_sources_keep_their_own_guard_and_read() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "one_line_arms_review_1871", true);
    for (i, arm, name, read) in [(0, "true", "s", "bb3[0]"), (1, "false", "t", "bb4[1]")] {
        let (_, r) = transport_record(&a, &format!("4#transport:{i}"));
        assert_eq!(r["route"][0], read);
        assert_eq!(r["label"], if arm=="false"{"In the else branch, "}else{"When c is true, "});
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .ends_with(&format!("to {name}.")));
    }
}

#[test]
fn shared_reference_converted_for_the_closure_keeps_its_operand() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "shapes/v13_s16_question_in_closure", true);
    for i in [1, 2] {
        let (_, r) = transport_record(&a, &format!("4#transport:{i}"));
        assert_eq!(
            r["route"],
            json!(["bb1[9]", "bb1[10]", "bb1[11]", "bb2[0]", "bb2[2]", "bb2[3]"])
        );
        assert_eq!(r["fact"]["delivery"]["parcel"]["Invocation"]["argument"], 0);
        assert!(r["explain"]
            .as_str()
            .unwrap()
            .contains("argument 1 of the closure"));
    }
}

#[test]
fn reference_demand_and_inferred_region_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "join_dot_fallback_1612", true);
    let (_, r) = transport_record(&a, "5#BorrowEnd@bb3[11]~bb4[0]/loan6");
    assert_eq!(r["fact"]["link"]["region_after"], true);
    assert_eq!(r["fact"]["loan"]["issue"], "bb3[5]");
    assert_eq!(r["fact"]["loan"]["source"]["name"], "*b5");
    for k in ["explain", "brief"] {
        assert!(r[k].as_str().unwrap().contains("lifetime continues"));
    }
}

#[test]
fn skipped_or_pattern_is_static_only() {
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "or_pattern_ref_last_use", true);
    // bb4's FalseEdge goes to bb6. The second alternative at
    // bb5[1] exists only in the compiler's analysis.
    let (_, r) = transport_record(&side, "3#BorrowEnd@bb9[4]~bb10[0]/loan0");
    assert_eq!(r["fact"]["loan"]["issue"], "bb5[1]");
    assert_eq!(r["fact"]["loan"]["source"]["name"], "t.1");
    assert_eq!(r["fact"]["link"]["unreachable"], true);
    for k in ["explain", "brief"] {
        let s = r[k].as_str().unwrap();
        assert!(s.contains("unreachable") && s.to_lowercase().contains("tracking"));
    }
    assert!(!side["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["fact"]["kind"] == "Borrow" && r["fact"]["loan"]["issue"] == "bb5[1]"));
}

#[test]
fn moved_variant_payload_is_not_an_additional_drop() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "vfix14c_nc14_expr_tree_eval", true);
    let skipped: Vec<_> = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["fact"]["kind"] == "NoPayload")
        .collect();
    let root = skipped
        .iter()
        .find(|r| r["witness"] == "Point(At(bb26[0]))")
        .unwrap();
    assert_eq!(root["fact"]["place"]["name"], "e");
    assert_eq!(root["fact"]["moves"].as_array().unwrap().len(), 4);
    let inner = skipped
        .iter()
        .find(|r| r["witness"] == "Point(At(bb15[0]))")
        .unwrap();
    assert_eq!(inner["fact"]["place"]["name"], "*inner");
    assert_eq!(inner["fact"]["variant"], "Neg");
    assert!(inner["evidence"]
        .as_str()
        .unwrap()
        .contains("[2: bb19, otherwise: bb20]"));
    for key in [
        "15#Drop@bb15[0]/((*_3)@2)",
        "15#Drop@bb26[0]/_1",
        "15#Drop@bb26[0]/(_1@1)",
        "15#Drop@bb26[0]/(_1@2)",
    ] {
        let row = a["obligations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["stmt"] == key)
            .unwrap();
        let proof=&a["records"][row["proof"].as_u64().unwrap() as usize];
        assert_eq!(proof["fact"]["kind"],"NoPayload");
        assert_eq!(proof["fact"]["checked"],true);
        assert_eq!(row["checked_drop_use"],true);
        assert_eq!(row["disposition"],"stated");
    }
}

#[test]
fn a_direct_mutable_borrow_needs_a_mutable_binding_but_a_reborrow_does_not() {
    // Removing mut from let mut s gives E0596. The callee's parameter
    // some_string is immutable and supplies &mut (*_1) for push_str.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_13_change_then_use");
    let direct = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Borrow"
                && r["fact"]["loan"]["source"]["name"] == "s"
                && r["fact"]["loan"]["kind"] == "Mutable"
        })
        .unwrap();
    assert_eq!(direct["fact"]["loan"]["needs_mut"], "s");
    assert!(direct["brief"]
        .as_str()
        .unwrap()
        .contains("requires mut on s"));
    let reserve = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Reserve")
        .unwrap();
    assert!(reserve["fact"]["loan"]["needs_mut"].is_null());
    assert!(!reserve["explain"]
        .as_str()
        .unwrap()
        .contains("requires mut"));
}

#[test]
fn a_constant_str_can_be_reborrowed_into_the_variable() {
    // bb0[2] _2 = const "hello"; bb0[3] _1 = &'?3 (*_2).
    // A subsequent copy of _1 is a separate handoff.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c4_10_str_literal_copy");
    assert!(rows.iter().any(|r| r["fact"]["origin"] == "StaticStr"
        && r["explain"] == "s now holds an immutable reference to a string literal."));
    let (_, rows) = render(dir.path(), "c4_08_string_slices");
    assert!(!rows.iter().any(|r| r["fact"]["origin"] == "StaticStr"));
}

#[test]
fn a_copy_field_does_not_make_the_struct_copy() {
    // In the Book's tuple struct replacing black.0 with black and
    // trying to print black.2 is E0382. With Copy the move is a copy.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_05_tuple_struct");
    assert!(rows
        .iter()
        .any(|r| r["fact"]["origin"]["Aggregate"]["record_copy"] == false
            && r["brief"]
                .as_str()
                .unwrap()
                .contains("owns a new Color")));
    let (_,log)=render_source(dir.path(),"copy_color",
        "#[derive(Clone, Copy)] struct Color(u8,u8,u8); fn main(){let black=Color(0,0,0); let b=black; println!(\"{} {}\",black.2,b.2);}",false);
    assert!(log["records"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["fact"]["origin"]["Aggregate"]["record_copy"] == true
            && r["explain"]
                .as_str()
                .unwrap()
                .contains("a Copy struct of type Color")));
}

#[test]
fn the_returned_type_matters_even_without_a_subsequent_move() {
    // check(i32) -> Result<i32, String> and double(&str) ->
    // Result<i32, ParseIntError> both reject a use after let r2 = r.
    let dir = tempfile::tempdir().unwrap();
    for fixture in [
        "c9_05_early_err_return",
        "c9_07_question_result_string",
        "c5_08_assoc_fn_square",
    ] {
        let (_, rows) = render(dir.path(), fixture);
        assert!(
            rows.iter()
                .any(|r| r["fact"]["origin"]["ReturnedAdt"]["copy"] == false
                    && r["fact"]["origin"]["ReturnedAdt"]["no_lifetimes"] == true
                    && r["explain"].as_str().unwrap().contains("now owns a")),
            "{fixture}"
        );
    }
    // Option<&i32> is Copy but does carry a lifetime argument.
    let (_, rows) = render(dir.path(), "c8_03_vec_get_match");
    assert!(rows
        .iter()
        .any(|r| r["fact"]["origin"]["ReturnedAdt"]["copy"] == true
            && r["fact"]["origin"]["ReturnedAdt"]["no_lifetimes"] == false
            && !r["brief"]
                .as_str()
                .unwrap()
                .contains("no lifetime arguments")));
}

#[test]
fn a_never_typed_arm_does_not_feed_an_uninitialized_value_to_the_join() {
    // bb3 panics. bb6 and bb7 both have _2 as a call destination
    // with normal target bb8. No other predecessor reaches bb8.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_11_unreachable_arm");
    let r = rows
        .iter()
        .find(|r| r["fact"]["usage"]["AfterDivergence"]["split"] == "bb2[3]")
        .unwrap();
    assert_eq!(r["fact"]["usage"]["AfterDivergence"]["diverges"], "bb3[1]");
    assert_eq!(
        r["fact"]["usage"]["AfterDivergence"]["definitions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("Every arm reaching this borrow initializes s."));
    let (_, rows) = render(dir.path(), "c9_06_panic_branch");
    assert!(rows.iter().any(
        |r| r["fact"]["usage"]["AfterDivergence"]["diverges"] == "bb6[0]"
            && r["brief"]
                .as_str()
                .unwrap()
                .contains("The other branch diverges.")
    ));
    let (_, rows) = render(dir.path(), "c6_07_if_let_else_string");
    assert!(!rows
        .iter()
        .any(|r| !r["fact"]["usage"]["AfterDivergence"].is_null()));
}

#[test]
fn reservation_activation_and_end_can_be_three_distinct_operations() {
    // bb9[5] reserves &mut _2 and bb9[8] activates it in entry.
    // map.len() before *count += 1 is E0502. It is legal afterward.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c8_14_hashmap_entry");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Activate" && r["fact"]["loan"]["issue"] == "bb9[5]")
        .unwrap();
    assert_eq!(r["role"], "dot");
    assert_eq!(r["witness"], "Point(At(bb9[8]))");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("You can’t use it directly during the borrow."));
    assert!(rows.iter().any(|s|s["node"]==r["node"] && s["fact"]["loan"]==r["fact"]["loan"]
        && s["explain"]=="On each pass, entry borrows map"));
    assert!(rows.iter().any(|s| s["fact"]["kind"] == "End"
        && s["fact"]["loan"]["index"] == r["fact"]["loan"]["index"]
        && s["witness"] != r["witness"]));
}

#[test]
fn a_field_update_requires_mut_on_its_binding() {
    // bb0[3] AddWithOverflow(copy (_1.0: u32), const 1_u32),
    // bb1[0] (_1.0: u32) = move (_2.0: u32); E0594 without mut.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "x01_field_compound_assign_main");
    assert!(rows
        .iter()
        .any(|r| r["fact"]["origin"]["Update"]["binding"] == "c"
            && r["brief"] == "Update c.n (requires mut on c)."));
    assert_eq!(
        rows.iter()
            .filter(|r| !r["fact"]["origin"]["Update"].is_null())
            .count(),
        1
    );
}

#[test]
fn an_anonymous_call_argument_does_not_change_the_receivers_dot() {
    // world_slice returns a &str. That reborrow goes into argument
    // two of push_str. Only argument one is the receiver z.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "anonymous_call");
    assert!(rows.iter().any(|r| r["role"] == "fn" && r["mark"].as_str().unwrap().starts_with("push_str>@L3:fn:call#occ-")
        && r["fact"]["kind"] == "Relay"
        && r["fact"]["argument"] == 2
        && r["fact"]["callee"] == "world_slice"));
    assert!(!rows
        .iter()
        .any(|r| r["mark"].as_str().unwrap().starts_with("z@") && r["fact"]["kind"] == "Relay"));
    let (_, rows) = render(dir.path(), "approx_element_ref_689");
    assert!(rows
        .iter()
        .any(|r| r["role"] == "dot" && r["mark"].as_str().unwrap().starts_with("n@L10:dot:acquire") && r["fact"]["via"]["Portion"]["mode"] == "Copy"));
}

#[test]
fn rc_has_no_deref_mut_and_the_drop_trait_is_not_an_ordinary_call() {
    // *b = 6 with mut b gives E0594. Calling c.drop() explicitly
    // produces E0040. The diagnostic item drop(c) consumes c.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_05_rc_strong_count");
    assert!(rows.iter().any(
        |r| r["fact"]["origin"]["ReturnedAdt"]["no_deref_mut"] == true
            && r["fact"]["dest"]["name"] == "b"
            && r["explain"]=="b now owns an Rc."
    ));
    let (svg, rows) = render(dir.path(), "c15_09_drop_early");
    // The argument moves into std::mem::drop at bb2[5]. A warning
    // against an explicit destructor call would misdescribe this line.
    assert!(rows.iter().any(|r| {
        r["fact"]["to"]["Call"]["explicit_drop"] == true
            && r["fact"]["kind"] == "Move"
            && r["fact"]["source"]["name"] == "c"
            && r["mark"] == "c>drop@L13:arrow:move"
            && r["route"] == json!(["bb2[4]", "bb2[5]"])
            && r["explain"] == "Move from c to drop."
            && r["brief"] == "Move from c to drop."
    }));
    assert!(!svg.contains("Rust forbids calling Drop::drop directly."));
}

#[test]
fn conditional_reborrow_follows_both_reaching_definitions() {
    // _17 = &(*_18) at bb11[0] reborrows the result of either
    // _18 = &(*_21) (Some) or _18 = &(*_22) (None), never both.
    let dir = tempfile::tempdir().unwrap();
    let (_, side) = render_with_census(dir.path(), "assign_arm_ref_binding_1327", true);
    for (key, origin, def, place) in [
        ("3#transport:1", "*x", "bb10[2]", 21),
        ("3#transport:2", "t", "bb9[2]", 3),
    ] {
        let (_, r) = transport_record(&side, key);
        let d = &r["fact"]["delivery"];
        assert_eq!(d["read"], "bb11[1]");
        assert_eq!(d["selection"][0], "bb11[0]");
        assert_eq!(d["selection"][1], def);
        assert_eq!(d["origin"]["Borrow"]["source"]["name"], origin);
        assert_eq!(d["origin"]["Borrow"]["source"]["id"]["local"], place);
    }
}

#[test]
fn a_span_can_outlast_the_readable_sibling() {
    // _5 = move (_2.1: String) in bb2, then moving t.0 is
    // conditional. t as a whole is unavailable in either case.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_issues/1804_rest_needs_no_drop_nested");
    let r = rows
        .iter()
        .find(|r| {
            r["mark"]
                .as_str()
                .unwrap()
                .starts_with("t@b6_p1@L9-10:line")
        })
        .unwrap();
    // An inserted &t.0 is accepted after L9 and L10, rejected
    // (E0382) after L11. A right on either earlier gap must stop
    // before the conditional move, even on a shared parent stroke.
    assert_eq!(r["brief"], "t.1 moved out. No whole use of t. Before L10, t.0 still usable.");
    let at=|line:&str|rows.iter().find(|q|q["mark"].as_str().unwrap().starts_with(line)).unwrap();
    assert_eq!(at("t@b6_p1@L10-11:line")["brief"],
        "t.1 moved out. No whole use of t. Before L11, t.0 still usable.");
    let r=at("t@b6_p1@L11-12:line");
    assert!(r["field_gap"].is_null());
    assert_eq!(r["fact"]["readable_fields"].as_array().unwrap().len(),0);
    assert_eq!(r["brief"], "t.1 moved out. No whole use of t.");
}

#[test]
fn self_update_has_a_source_and_a_later_restoration() {
    // bb5[0] constructs _4 with move (_1.1), while the separate
    // assignment at bb7[0] restores _1 from _4.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1636_self_struct_update");
    for (point, text) in [
        ("bb5[0]", "moves p.b out for reuse in the assignment"),
        ("bb7[0]", "puts the original value back in p.b"),
    ] {
        assert!(rows
            .iter()
            .any(|r| r["witness"] == format!("Point(At({point}))")
                && r["explain"].as_str().unwrap().contains(text)));
    }
}

#[test]
fn two_tests_can_select_the_same_variant() {
    // v.first() and v.last() are distinct Option results. Both
    // switchInt discriminants must be 1 for the move of s.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_issues/1782_iflet_brace_own_line");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "s>_t@L7:arrow:move")
        .unwrap();
    assert_eq!(r["label"], "When both tests match Some, ");
    let terms = &r["cue"]["All"];
    assert_eq!(terms[0][0], "bb10[3]");
    assert_eq!(terms[1][0], "bb14[3]");
}

#[test]
fn closure_sum_returns_the_value_component() {
    // _4 = AddWithOverflow(copy _3, const 1_i32), assert(!move
    // (_4.1: bool)) -> bb1, _0 = move (_4.0: i32).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_01_closure_param");
    let r = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Output" && r["fact"]["source"]["name"] == "x")
        .unwrap();
    assert_eq!(r["witness"], "Point(At(bb1[0]))");
    assert_eq!(r["fact"]["operation"], "sum");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("sum, computed with a copy of x"));
}

#[test]
fn a_shared_test_reached_by_disjunction_needs_both_routes() {
    // With c false, a and b true still reach the test of d.
    // Neither c nor (a && b) is a necessary condition on its own.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_source(
        dir.path(),
        "shared_test",
        r#"
    fn f(a:bool,b:bool,c:bool,d:bool,s:String){
        if (a && b) || c {
            if d { drop(s); }
        }
    }
    "#,
        true,
    );
    let r = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["fact"]["kind"] == "Move" && r["fact"]["source"]["name"] == "s")
        .unwrap();
    assert!(r["arm"].is_string());
    assert_eq!(r["label"], "On this path, ");
    assert!(r["cue"].is_null());
}

#[test]
fn a_tuple_slot_can_be_read_after_the_other_moves() {
    // Moving tp.0 leaves tp.1 initialized on both entries to bb13.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "arm_local_lender_outer_holder_1498");
    let r = rows
        .iter()
        .find(|r| r["mark"] == "tp@L36-37:line:full_privilege")
        .unwrap();
    assert_eq!(r["fact"]["access"]["Partial"]["missing"]["name"], "tp.0");
    assert_eq!(r["fact"]["access"]["Partial"]["readable"]["name"], "tp.1");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("can still read tp.1"));
}

#[test]
fn a_clone_receiver_binds_the_original_ref_operation() {
    // bb1[3] borrows _1, then the next terminator calls clone.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c4_01_clone", true);
    assert!(!a["unproved"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["reason"] == "compiler occurrence mismatch"));
    let r = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mark"] == "s1@L3:call:pass_by_static_reference")
        .unwrap();
    assert_eq!(r["fact"]["loan"]["issue"], "bb1[3]");
    assert_eq!(r["fact"]["loan"]["source"]["id"]["local"], 1);
}

#[test]
fn replacing_the_reference_field_kills_a_present_loan() {
    // bb1[11] creates the mutable reborrow. Assigning to (_2.0)
    // at bb1[12] kills that loan, even with an outliving region.
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "self_assign_mut_ref_1556", true);
    let r = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["witness"] == "Edge(bb1[12], bb1[13])" && r["fact"]["loan"]["issue"] == "bb1[11]"
        })
        .unwrap();
    assert_eq!(r["fact"]["link"]["conditional"], false);
    assert_eq!(r["fact"]["link"]["replacement"]["name"], "p.r");
    assert!(r["explain"]
        .as_str()
        .unwrap()
        .contains("lifetime continues"));
}

#[test]
fn shared_endings_name_the_fields_that_received_the_reborrows() {
    // _11 = &_3; _10 = &(*_11); _13 = &_3; _12 = &(*_13);
    // _9 = P {a: move _10, b: move _12}; _4 = move _9.
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "borrow_struct_overwrite_whole");
    for (issue, via, dest) in [("bb3[19]", "bb3[20]", "p.a"), ("bb3[23]", "bb3[24]", "p.b")] {
        let r = records
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "End"
                    && r["fact"]["loan"]["issue"] == issue
                    && r["fact"]["loan"]["source"]["name"] == "z"
            })
            .unwrap();
        let component = &r["fact"]["operand"]["Component"];
        assert_eq!(component["dest"]["name"], dest);
        assert_eq!(
            component["route"],
            json!([issue, via, "bb3[25]", "bb3[28]"])
        );
        for key in ["brief", "explain"] {
            assert!(r[key]
                .as_str()
                .unwrap()
                .contains(&format!("borrow of z for {dest}")));
        }
    }
}

#[test]
fn unique_loop_exit_is_not_a_fresh_test_on_the_suffix() {
    // The only other successor of bb3[5] is bb5. Its goto bb1
    // leads back through the increment to the test. The bb4 call
    // still belongs inside break. StorageDead(_1) follows the loop.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "m_04_loop_break_string");
    let end = rows.iter().find(|r| r["fact"]["kind"] == "StorageEnd"
        && r["fact"]["place"]["name"] == "counter").unwrap();
    assert_eq!(end["cue"]["LoopExit"]["repeat"], "bb5[0]");
    assert_eq!(end["label"], "After the loop, ");
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "Result"
        && r["label"] == "When counter == 3, "));
}

#[test]
fn additional_marks_are_visible_on_both_light_and_dark_timelines() {
    // Additional events use column dots. The old margin strip and
    // unpainted function icons are disallowed in either theme.
    let dir = tempfile::tempdir().unwrap();
    let mut found = BTreeSet::new();
    for fixture in [
        "adapter_loops_on_mut_1066",
        "advanced_deref",
        "approx_element_ref_689",
        "c4_07_first_word_loop",
        "c13_02_fnonce_move_return",
        "c5_09_can_hold",
        "x14_nested_string_fn",
    ] {
        let (svg, _) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        assert!(!svg.contains("#extra-") && !svg.contains(":fn:result"));
        for n in doc.descendants().filter(|n| {
            n.attribute("data-rv-id").is_some_and(|id| id.contains("#occ-")) ||
                n.has_attribute("data-rv-temporary")
        }) {
            let kind = n.attribute("data-rv-kind").unwrap();
            found.insert(kind.to_owned());
            assert_eq!(n.attribute("fill"), Some("var(--rv-code)"), "{fixture}");
            assert!(!n.has_attribute("data-rv-temporary"));
            if kind=="fn"{
                assert!(n.has_tag_name("text"));
                assert_eq!(n.text(),Some("f"));
                assert!(n.has_attribute("data-rv-call"));
                assert!(n.has_attribute(replay::TEXT) && n.has_attribute(replay::BRIEF));
            }
            if kind=="dot"{
                assert!(n.has_tag_name("circle"));
                assert!(n.attribute("r").unwrap().parse::<f32>().unwrap()>=4.);
                assert!(n.has_attribute(replay::TEXT) && n.has_attribute(replay::BRIEF));
                let label=n.attribute("data-rv-var").unwrap();
                assert!(doc.descendants().any(|q|q.attribute("data-rv-kind")==Some("header") &&
                    q.attribute("data-rv-var")==Some(label)), "{fixture} {label}");
            }
        }
    }
    assert_eq!(found, ["dot", "fn"].map(str::to_owned).into());
}

#[test]
fn all_the_earlier_assertions_are_required() {
    let d=tempfile::tempdir().unwrap();
    let (_,r)=render(d.path(),"p4_indexed_review");
    // Preserve the whole proof and show only continuing alternatives.
    let row=r.iter().find(|p|p["mark"].as_str().unwrap().contains("@L71:") &&
        p["cue"].to_string().matches("AssertSuccess").count()==3).unwrap();
    assert!(!row["label"].to_string().contains("assert"));
    assert!(!row["brief"].to_string().contains("above pass"));
}
#[test]
fn the_other_match_arm_does_not_freeze_the_owner(){
    let d=tempfile::tempdir().unwrap();
    let (_,r)=render(d.path(),"rv3_issues/1865_match_arm_assignment");
    assert!(!r.iter().any(|p|p["mark"].as_str().unwrap().contains("@L7-8:") &&
        p["fact"]["place"]["name"]=="s" && p["fact"]["access"]=="SharedLoan"));
}
#[test]
fn an_unfinished_block_cannot_authorize_a_read(){
    let d=tempfile::tempdir().unwrap();
    let (_,r)=render(d.path(),"block_break_and_tail_move_1504");
    assert!(!r.iter().any(|p|p["mark"].as_str().unwrap().contains("@L11-13:") &&
        p["fact"]["place"]["name"]=="t" && p["fact"]["access"]=="Read"));
}
#[test]
fn three_direct_uses_have_only_one_final_caller_boundary(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"caller-three",r#"
fn use_ref(x:&i32){
    let a=*x;
    let b=*x;
    let c=*x;
}
"#,true);
    let ends=a["records"].as_array().unwrap().iter().filter(|r|r["fact"]["kind"]=="CallerBoundary").collect::<Vec<_>>();
    assert_eq!(ends.len(),1);
    assert!(ends[0]["mark"].as_str().unwrap().contains("@L5:"));
}
#[test]
fn a_pointer_to_a_reference_slot_is_an_exposure(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"raw-slot",r#"
fn f(x:&i32){
    let r=x;
    let p=&raw const r;
    let y=*r;
}
"#,true);
    assert!(!a["records"].as_array().unwrap().iter().any(|r|r["fact"]["kind"]=="LastUse"&&r["fact"]["holder"]["name"]=="r"));
}
#[test]
fn reserve_then_transfer_to_push(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"c8_06_vec_push_string",true);
    assert!(a["obligations"].as_array().unwrap().iter().any(|x|x["role"]=="Reservation"&&
        x["proof"].as_u64().is_some_and(|i|a["records"][i as usize]["fact"]["kind"]=="Reserve")));
}

#[test]
fn nested_let_in_a_closure_counts_enclosing_shadows() {
    // The captured String becomes a new x, then len returns a usize
    // into a third lexical x. The debug scopes alone see only two.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"p4_declarations");
    for (mark,name) in [("x₂@","x₂"),("x₃@","x₃"),("len>x₃@","x₃")] {
        let r=rows.iter().find(|r| r["mark"].as_str().unwrap().starts_with(mark)
            && matches!(r["fact"]["kind"].as_str(),Some("Store"|"Result"))).unwrap();
        assert_eq!(r["fact"]["dest"]["name"],name);
        for style in ["explain","brief"]{assert!(r[style].as_str().unwrap().contains(name));}
    }
}
#[test]
fn both_captions_keep_the_nested_lender_and_exit() {
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(dir.path(),"shapes/cr_n18_nested_enum",true);
    let (_,r)=transport_record(&a,"3#BorrowEnd@bb6[10]~bb7[0]/loan5");
    assert_eq!(r["fact"]["loan"]["issue"],"bb6[1]");
    for style in ["explain","brief"]{
        let s=r[style].as_str().unwrap();
        assert!(s.contains("the Ok part of the Some part of o") && s.contains("len") && s.contains("for s"));
        assert!(s.split_whitespace().count()<=25);
    }
}

#[test]
fn vector_elements_use_the_projected_destination_column() {
    // The two vectors in Two have separate allocations but the
    // enclosing aggregate is installed by one statement.
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(dir.path(),"adapter_loops_on_mut_1066",true);
    let records=a["records"].as_array().unwrap();
    for name in ["t.a","t.b"] {
        let r=records.iter().find(|r|r["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"]==format!("{name}[0]")).unwrap();
        let binding=&r["fact"]["delivery"]["destination"]["Binding"];
        assert_eq!(binding["root"]["projection"],json!([]));
        assert_eq!(binding["dest"]["id"]["projection"].as_array().unwrap().len(),1);
        assert!(r["mark"].as_str().unwrap().starts_with(&format!("{name}@L42:dot:")));
    }
}

// Permission at a source gap is a borrow-check question. The drawn
// continuation may omit a cleanup block, a shadowed match candidate,
// an uninhabited variant or a call's apparent return.
#[test]
fn restrictions_survive_invisible_successors() {
    let dir = tempfile::tempdir().unwrap();
    for (label, name, rejects, src) in [
        ("guard", "x", true, r#"struct Guard<'a>(&'a mut i32);
impl Drop for Guard<'_> { fn drop(&mut self) { *self.0 += 1; } }
fn work() {}
fn main() {
    let mut x = 0;
    let g = Guard(&mut x);
    println!("{}", g.0);
    loop {
        work();
        // probe
    }
}
"#),
        ("endless", "s", true, r#"struct Guard<'a>(&'a mut String);
impl Drop for Guard<'_> { fn drop(&mut self) {self.0.push('!');} }
fn main(){
    let mut s=String::from("hi");
    let _g=Guard(&mut s);
    loop {
        // probe
    }
}
"#),
        ("fake", "s", true, r#"enum Empty {}
fn f(x: Option<Empty>) {
    let mut s = String::from("hi");
    let r = &mut s;
    let t = (x, r);
    // probe
    match t { (None, _) => {} }
}
fn main(){f(None)}
"#),
        ("shadow", "s", true, r#"fn main() {
    let mut s = String::from("hi");
    let r = &mut s;
    // probe
    match 0 {
        _ => {},
        _ => { let _ = r.len(); }
    }
}
"#),
        ("unit", "s", true, r#"fn main() {
    let mut s = String::from("hi");
    let r = &mut s;
    let f = || -> () { panic!(); };
    // probe
    f();
    let _ = r.len();
}
"#),
        ("diverge", "s", false, r#"fn main() {
    let mut s = String::from("hi");
    let r = &mut s;
    let f = || { panic!(); };
    // probe
    f();
    let _ = r.len();
}
"#),

    ] {
        let gap = src.lines().position(|l| l.contains("// probe")).unwrap()+1;
        let (svg, side) = render_source(dir.path(), label, src, true);
        fs::write(dir.path().join("probe.rs"), src.replace("// probe", &format!("let _read = &{name};"))).unwrap();
        let result = Command::new("rustc")
            .args(["--edition=2024", "-Awarnings", "--emit=metadata", "probe.rs"])
            .current_dir(dir.path()).output().unwrap();
        let diagnostic = String::from_utf8_lossy(&result.stderr);
        assert_eq!(diagnostic.contains("error[E0502]"), rejects, "{label} {diagnostic}");
        assert_eq!(result.status.success(), !rejects, "{label} {diagnostic}");
        let doc = Document::parse(&svg).unwrap();
        let mut denies = false;
        for n in doc.descendants() {
            let Some(id) = n.attribute("data-rv-id") else { continue };
            let Some(range) = id.strip_prefix(&format!("{name}@L")).and_then(|s|s.split_once(":line:")).map(|x|x.0) else {continue};
            let Some((lo,hi)) = range.split_once('-') else {continue};
            if !(lo.parse::<usize>().unwrap()..hi.parse::<usize>().unwrap()).contains(&gap) {continue}
            if rejects {
                assert!(id.ends_with("revoked_privilege"),"{label} {id}");
                assert!(n.attribute(replay::TEXT).is_some_and(|t| t.contains("mutably borrowed") && !t.contains("You can read")), "{label} {id}");
                if label=="fake" {
                    // r moved into tuple t. The checked successor still
                    // requires the reference in t, not the moved local.
                    assert_eq!(n.attribute(replay::BRIEF),Some("s is mutably borrowed through t. No direct use."));
                    assert!(n.attribute(replay::TEXT).unwrap().contains("through t."));
                }else{
                    assert!(n.attribute(replay::BRIEF).is_some_and(|t| t.contains("No direct access")), "{label} {id}");
                }
            }
            denies |= id.ends_with("revoked_privilege");
        }
        assert_eq!(denies,rejects,"{label} gap {gap}");
        if rejects {
            assert!(!side["records"].as_array().unwrap().iter().any(|p| {
                p["fact"]["kind"] == "End" && p["fact"]["loan"]["source"]["name"] == name &&
                    p["mark"].as_str().and_then(|m|m.split_once("@L")).and_then(|(_,s)|s.split(':').next()?.parse::<usize>().ok())
                    .is_some_and(|line|line < gap)
            }),"{label} says the loan ended before the rejected read");
        }
    }
}

#[test]
fn written_guard_and_literal_keep_their_complete_paths(){
    let dir=tempfile::tempdir().unwrap();
    let (_,records)=render(dir.path(),"c6_10_match_guard");
    for (mark,label) in [("n>x@L4:arrow","x if x < 0"),("msg@L4:dot","x if x < 0"),("msg@L5:dot","0")] {
        let r=records.iter().find(|p|p["mark"].as_str().unwrap().starts_with(mark)).unwrap();
        assert_eq!(r["label"],format!("In the {label} arm, "));
        let path=&r["cue"]["WrittenArm"]["path"];
        if label=="0" {assert_eq!(path["All"].as_array().unwrap().len(),2)}
        else {assert_eq!(path["Comparison"]["value"],true)}
    }
}
#[test]
fn shared_arm_is_proved_separately_for_every_sentence() {
    let dir=tempfile::tempdir().unwrap();
    let (svg,records)=render(dir.path(),"c8_03_vec_get_match");
    let same=records.iter().filter(|r|r["mark"].as_str().unwrap().starts_with("third₂@L5:dot")).collect::<Vec<_>>();
    assert!(same.len()>=4);
    for r in &same[1..] {
        assert_eq!(r["scope_anchor"],same[0]["id"]);
        assert_eq!(r["arm"],same[0]["arm"]);
        assert_eq!(r["cue"],same[0]["cue"]);
    }
    let doc=Document::parse(&svg).unwrap();
    let n=doc.descendants().find(|n|n.attribute("data-rv-id")==same[0]["mark"].as_str()).unwrap();
    for style in [replay::TEXT,replay::BRIEF]{assert_eq!(n.attribute(style).unwrap().matches("In the Some arm").count(),1)}
}

#[test]
fn async_bodies_have_no_records() {
    // Bodies 5 and 8 are the coroutines of take and run, 4 and 7 the fns
    // that make them. Only main (9) is drawn.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "shapes/cr_p06_async", true);
    for hidden in ["_task_context","poll_context","poll context","get_context","polling",".await"]{
        assert!(!svg.contains(hidden),"{hidden}");
    }
    let records=side["records"].as_array().unwrap();
    assert!(!records.is_empty() && records.iter().all(|r|r["body"]==9),"{records:?}");
    let (_, call) = transport_record(&side, "9#transport:0");
    assert!(call["explain"].as_str().unwrap().contains("future returned by run"));
    assert_eq!(call["label"], Value::Null);
}

#[test]
fn lexical_unit_async_tail() {
    // In run's coroutine, _4 carries n across L7 and ends at L8.
    // main makes the future and drops it without entering that body.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "shapes/cr_p06_async", true);
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| n.attribute("data-rv-line") == Some("10")));
    assert!(!doc.descendants().any(|n| n.attribute("data-rv-line") == Some("8")));
    assert!(side["records"].as_array().unwrap().iter().all(|r| {
        let mark = r["mark"].as_str().unwrap();
        !mark.starts_with("n@L8:") && r["body"] != 8
    }));
}

#[test]
fn qualified_call_keeps_case_in_a_caption() {
    // The two ordinary String::from calls and the creation of _future
    // stay visible. The third call writes _3 inside the coroutine.
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(dir.path(), "vec_closure_cleanup_1779", true);
    let doc = Document::parse(&svg).unwrap();
    for id in ["String::from>after_abort@L19:fn:move", "String::from>after_branch@L24:fn:move"] {
        let call = review_paths::at(&doc, id);
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(call.attribute(attr), Some("String::from"));
        }
    }
    let _ = review_paths::at(&doc, "_future@L40:dot:acquire");
    assert!(!svg.contains("after_panic") && !svg.contains("string::from"));
    assert!(side["records"].as_array().unwrap().iter().all(|r| {
        !r["mark"].as_str().unwrap().contains("after_panic")
    }));
}

#[test]
fn a_second_capture_proves_both_parent_environments() {
    let dir=tempfile::tempdir().unwrap();
    for (fixture,name,ref_count) in [
        ("shapes/cr_p05_nested_closure", "s", 2),
        ("shapes/v13b_f06_nested_closures_move_ref", "name", 1),
    ] {
        let (_,side)=render_with_census(dir.path(),fixture,true);
        let mut seen=BTreeSet::new();
        for row in side["obligations"].as_array().unwrap() {
            let Some(id)=row["stmt"].as_str() else{ continue };
            if !id.starts_with("5#Borrow"){continue}
            let (_, r)=transport_record(&side,id);
            assert!(r["explain"].as_str().unwrap().starts_with("Inside the inner closure, "));
            assert!(r["mark"].as_str().unwrap().starts_with(&format!("{name}@L")));
            let capture=&r["capture"];
            assert_eq!(capture["outer"],3);
            assert_eq!(capture["through"][0][0],4);
            assert_eq!(capture["through"][0][1],0);
            assert_eq!(capture["through"][0][4]["projection"].as_array().unwrap().len(),1+ref_count);
            seen.insert(r["fact"]["kind"].as_str().unwrap());
        }
        assert_eq!(seen,BTreeSet::from(["Borrow","End"]));
    }
}

#[test]
fn explicit_skip_cannot_hide_either_visible_endpoint() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "mixed-skip", r#"
fn main() {
    let source = String::from("visible");
    let concealed = source; // rustviz: skip
    let dest = concealed;
    let opt = String::from("absent"); // rustviz: skip
    let r = &opt;
    println!("{r} {dest}");
    let secret = String::from("hidden"); // rustviz: skip
    let holder = Some(&secret);
    drop(holder);
}
"#,true);
    for (name, surface) in [
        ("Move@bb1[2]/_1","source@"), ("Move@bb1[5]/_2","dest@"),
        ("Borrow@bb2[2]/loan0","r@"), ("BorrowEnd@bb5[4]~bb6[0]/loan0","r@"),
        ("Borrow@bb7[3]/loan4","holder@"), ("BorrowEnd@bb7[10]~bb8[0]/loan4","holder@"),
        ("transport:0","source@"), ("transport:1","dest@")
    ] {
        let (row,r)=transport_record(&side,&format!("3#{name}"));
        assert!(row["c5"].is_null(),"{row}");
        assert!(r["mark"].as_str().unwrap().starts_with(surface),"{r}");
    }
    for hidden in ["concealed","opt","secret"]{
        assert!(!svg.contains(&format!("data-rv-var=\"{hidden}\"")));
    }
    let hidden=side["obligations"].as_array().unwrap().iter()
        .filter(|r|r["role"]=="Drop" && r["c5"].is_object()).collect::<Vec<_>>();
    assert_eq!(hidden.len(),2);
    assert!(hidden.iter().all(|r|r["proof"].is_null()));
}

#[test]
fn skip_is_a_source_comment_on_a_binding() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "fake-skip", r#"
fn main(){
    let marker = String::from("// rustviz: skip");
    let other = marker; /* // rustviz: skip */
    let q = String::new(); // rustviz: skip
    drop(other);
}
"#,true);
    for name in ["marker","other"]{
        assert!(svg.contains(&format!("data-rv-var=\"{name}\"")));
    }
    for row in side["obligations"].as_array().unwrap() {
        if row["c5"].is_object(){assert_eq!(row["c5"]["skip_line"],5,"{row}")}
        if row["role"]=="Move" {assert!(row["proof"].is_number() && row["c5"].is_null())}
    }
    assert!(side["obligations"].as_array().unwrap().iter().any(|o|
        o["role"]=="Drop" && o["c5"]["skip_line"]==5 && o["proof"].is_null()));
}

#[test]
fn cleanup_is_relevant_when_it_keeps_the_loan_live() {
    let dir=tempfile::tempdir().unwrap();
    let (_,side)=render_with_census(dir.path(),"diverging_field_holder_1884",true);
    let keeps=side["records"].as_array().unwrap().iter().filter(|p|
        p["fact"]["cleanup_holder"].is_object()).collect::<Vec<_>>();
    assert_eq!(keeps.len(),1);
    let p=keeps[0];
    assert_eq!(p["fact"]["cleanup_holder"]["name"],"guard");
    assert!(p["mark"].as_str().unwrap().starts_with("text@"));
    for style in ["explain","brief"] {
        let s=p[style].as_str().unwrap();
        assert!(s.contains("unwind") && s.contains("guard") && s.contains("text"),"{s}");
    }
    let (_,side)=render_source(dir.path(),"endless-guard",r#"
struct Guard<'a>(&'a mut String);
impl Drop for Guard<'_>{fn drop(&mut self){self.0.push('!')}}
fn forever(mut x:String)->! {
    let g=Guard(&mut x);
    loop {}
}
fn returning(mut x:String) {
    let g=Guard(&mut x);
    std::hint::spin_loop();
}
"#,true);
    let keeps=side["records"].as_array().unwrap().iter().filter(|p|
        p["fact"]["cleanup_holder"].is_object()).collect::<Vec<_>>();
    assert_eq!(keeps.len(),1);
    assert!(keeps[0]["mark"].as_str().unwrap().contains("@L5-6:"));
}

#[test]
fn assertion_failure_report_is_internal_but_both_operands_are_real() {
    let dir=tempfile::tempdir().unwrap();
    let (_,side)=render_with_census(dir.path(),"c13_06_iter_map_collect",true);
    for p in side["records"].as_array().unwrap() {
        for style in ["explain","brief"] {
            let s=p[style].as_str().unwrap();
            assert!(!s.contains("failure report") && !s.contains("assertion fails")
                && !s.contains("assert_eq! succeeds"),"{s}");
        }
    }
    let (_,left)=transport_record(&side,"3#transport:0");
    assert_eq!(left["fact"]["usage"]["Assertion"]["comparison"],"bb10[15]");
    let report=side["obligations"].as_array().unwrap().iter()
        .find(|o|o["stmt"]=="3#transport:1").unwrap();
    assert!(report["proof"].is_null());
    assert_eq!(report["c1"]["call"],"bb13[18]");
    assert_eq!(report["c1"]["operand"],1);
}

#[test]
fn a_write_ends_a_direct_use_and_changes_the_referent(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"through-slot",r#"
fn example() {
    let mut x = 0;
    let r = &mut x;
    *r += 1;
    let u=String::new();
    let b=String::new();
    let mut y=&b;
    let w=&mut y;
    *w=&u;
    println!("{w}");
    println!("{y}");
}
"#,true);
    let ps=a["records"].as_array().unwrap();
    let typed=|from:&str|ps.iter().find(|p|p["fact"]["kind"]=="ReferentWrite" &&
        p["fact"]["holder"]["name"]==from).unwrap();
    let x=typed("r");
    assert!(x["mark"].as_str().unwrap().starts_with("x@L5:dot"));
    assert!(ps.iter().any(|p|p["fact"]["kind"]=="DirectLimit" &&
        p["witness"]==x["witness"] && p["fact"]["holder"]["name"]=="r"));
    let y=typed("w");
    assert!(y["mark"].as_str().unwrap().starts_with("y@L10:dot"));
    for style in ["explain","brief"] {
        let s=y[style].as_str().unwrap();
        assert!(s.contains("y") && s.contains("point") && s.contains("u."),"{s}");
    }
    assert_eq!(a["components"].as_array().unwrap().iter().filter(|c|c["role"]=="ReferentWrite" &&
        c["proof"].is_number()).count(),2);
}

#[test]
fn a_repointed_writer_needs_one_reaching_definition(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"different-bases",r#"
fn f(c:bool){
    let (mut x,mut y)=(0,0);
    let mut r=&mut x;
    if c { r=&mut y; }
    *r=9;
    println!("{x} {y}");
}
"#,true);
    assert!(!a["records"].as_array().unwrap().iter().any(|p|p["fact"]["kind"]=="ReferentWrite"));
}

#[test]
fn reference_limits_and_guard_views_are_distinct(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"c6_10_match_guard",true);
    let ps=a["records"].as_array().unwrap();
    let r=ps.iter().find(|p|p["fact"]["usage"]["Guard"]["binding"]=="x").unwrap();
    assert!(r["mark"].as_str().unwrap().starts_with("n@L4:dot"));
    assert!(r["explain"].as_str().unwrap().contains("reassign n"));
    let (_,a)=render_source(d.path(),"dead-leg",r#"
fn f(flag:bool){
    let s=String::new();
    let r=&s;
    if flag { println!("{r}"); } else { drop(s); }
}
"#,true);
    let rows=a["records"].as_array().unwrap();
    let edges=rows.iter().filter(|p|p["fact"]["limit"]=="Branch" && p["fact"]["holder"]["name"]=="r").collect::<Vec<_>>();
    assert_eq!(edges.len(),1);
    let e=edges[0];
    assert!(e["witness"].as_str().unwrap().starts_with("Edge("));
    assert_eq!(e["label"],"In the else branch, ");
    assert_eq!(e["cue"]["Boolean"]["value"],false);
}

#[test]
fn writes_via_the_loop_entry_and_guard_have_owner_dots(){
    for (file,name,via) in [
        ("c8_05_vec_for_mut","v","Item"),
        ("c13_08_iter_mut","v","Item"),
        ("c8_14_hashmap_entry","map","Calls"),
        ("c15_08_rc_refcell","value","Guard"),
        ("x05_refcell_deref_assign","c","Guard"),
    ]{
        let dir=tempfile::tempdir().unwrap();
        let (_,a)=render_with_census(dir.path(),file,true);
        let c=a["components"].as_array().unwrap().iter().find(|r|r["role"]=="ReferentWrite").unwrap();
        let p=&a["records"][c["proof"].as_u64().unwrap() as usize];
        assert_eq!(p["fact"]["kind"],"IndirectWrite");
        assert!(p["mark"].as_str().unwrap().starts_with(&format!("{name}@")),"{file} {p}");
        assert!(p["fact"]["via"][via].is_object());
    }
}

#[test]
fn joined_thread_drops_the_owned_capture_inside_the_closure(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"c13_04_thread_spawn_move",true);
    let ps=a["records"].as_array().unwrap();
    let drop=ps.iter().find(|p|p["fact"]["kind"]=="Drop" && p["fact"]["place"]["name"]=="the captured list").unwrap();
    assert_eq!(drop["fact"]["how"]["Member"]["owner"]["name"],"the closure");
    assert!(drop["mark"].as_str().unwrap().starts_with("list@L5:dot"));
    assert!(drop["explain"].as_str().unwrap().contains("Inside the closure"));
    assert!(ps.iter().any(|p|p["explain"].as_str().unwrap().contains("spawn moves to join")));
}

#[test]
fn a_selected_return_is_a_reborrow_through_each_mutable_parameter(){
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_source(dir.path(),"pick",r#"
fn pick<'a>(c:bool,m:&'a mut String,n:&'a mut String)->&'a mut String{
    if c { m } else { n }
}
fn copied<'a>(c:bool,m:&'a String,n:&'a String)->&'a String{
    if c { m } else { n }
}
"#,true);
    let ps=a["records"].as_array().unwrap();
    for (name,condition) in [("m","true"),("n","false")]{
        let r=ps.iter().find(|r|r["fact"]["usage"]["Returned"]["holder"]["name"]==name).unwrap();
        assert!(r["mark"].as_str().unwrap().contains(">caller@L3:arrow:mutable_borrow"));
        assert_eq!(r["label"],if condition=="false"{"In the else branch, "}else{"When c is true, "});
        assert_eq!(r["cue"]["Boolean"]["value"],condition=="true");
        assert!(r["brief"].as_str().unwrap().contains(&format!("mutable reborrow through {name}")));
        assert!(ps.iter().any(|q|q["fact"]["kind"]=="Copy" && q["fact"]["source"]["name"]==name &&
            q["mark"].as_str().unwrap().contains(">caller@L6:arrow:copy")));
    }
}

#[test]
fn the_let_else_dot_explains_the_source_after_success(){
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(dir.path(),"c6_08_let_else",true);
    let r=a["records"].as_array().unwrap().iter().find(|p|p["fact"]["kind"]=="PartTaken").unwrap();
    assert!(r["mark"].as_str().unwrap().starts_with("s@L4:dot:move"));
    assert_eq!(r["fact"]["part"]["name"],"the String in s");
    for style in ["explain","brief"]{
        let s=r[style].as_str().unwrap();
        assert!(s.starts_with("When Rust matches Some, ") && s.contains("can’t use s as a whole"),"{s}");
    }
}

#[test]
fn each_block_assignment_drops_the_old_x_at_completion(){
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(dir.path(),"destructuring_assign_block_1253",true);
    for line in [17,31,43,60]{
        assert!(a["records"].as_array().unwrap().iter().any(|p|p["fact"]["kind"]=="Drop" &&
            p["fact"]["place"]["name"]=="x" && p["fact"]["decision"]=="Replacement" &&
            p["mark"].as_str().unwrap().contains(&format!("@L{line}:dot:owner_drop_at_reassign")) &&
            p["explain"].as_str().unwrap().contains("drops the old value in x")));
    }
}

#[test]
fn a_for_loop_names_the_input_and_items_without_hidden_next_calls() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "c8_15_vec_for_by_value", true);
    let ps = a["records"].as_array().unwrap();
    let transfer = ps.iter().find(|p| p["fact"]["source"]["name"] == "v"
        && p["fact"]["kind"] == "Move" && p["fact"]["to"]["Call"]["for_loop"] == true).unwrap();
    for style in ["explain", "brief"] {
        assert!(transfer[style].as_str().unwrap().contains("from v to the for loop"));
        for p in ps {
            let text = p[style].as_str().unwrap();
            assert!(!text.contains("next returns") && !text.contains("call to next") &&
                !text.contains("into_iter") && !text.contains("You can read it"), "{text}");
        }
    }
    let (_, a) = render_with_census(dir.path(), "c13_10_iter_next", true);
    assert!(a["records"].as_array().unwrap().iter().any(|p|
        p["fact"]["kind"] == "Activate" &&
        p["fact"]["method"]["method"]=="next" && p["explain"].as_str().unwrap().starts_with("mutably")
        && a["records"].as_array().unwrap().iter().any(|s|s["node"]==p["node"]
            && s["fact"]["loan"]==p["fact"]["loan"] && s["explain"]=="next borrows v1_iter")));
}

#[test]
fn fallible_initializer_has_two_distinct_storage_ends() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_with_census(dir.path(), "x10_existing_question_mark", true);
    let records = a["records"].as_array().unwrap();
    for (site, success) in [("bb5[12]", true), ("bb7[4]", false)] {
        let p = records.iter().find(|p| p["fact"]["kind"] == "StorageEnd"
            && p["witness"] == format!("Point(At({site}))")).unwrap();
        assert_eq!(p["fact"]["initialized"], success);
        for style in ["explain", "brief"] {
            let words = p[style].as_str().unwrap();
            assert!(words.contains(if !success { "without initializing n" }
                else if style=="brief" {"n leaves scope"} else {"n goes out of scope"}), "{words}");
        }
    }
}

#[test]
fn guard_of_a_temporary_is_stated_on_the_pattern_binding() {
    let dir = tempfile::tempdir().unwrap();
    let (_,side)=render_with_census(dir.path(),"scrutinee_temp_split_1386",true);
    for (name, line, copy) in [("r",39,false),("r",46,false),("n",84,true),("a",84,false),("b",84,false)]{
        let p=side["records"].as_array().unwrap().iter().find(|p|
            p["fact"]["kind"]=="GuardView" && p["fact"]["binding"]["name"]==name &&
            p["mark"].as_str().unwrap().contains(&format!("@L{line}:dot:"))).unwrap();
        assert!(p["mark"].as_str().unwrap().starts_with(&format!("{name}@")));
        assert_eq!(p["fact"]["copy"],copy);
        assert_ne!(p["fact"]["slot"]["local"],p["fact"]["binding"]["id"]["local"]);
        for style in ["explain","brief"] {
            let text=p[style].as_str().unwrap();
            assert!(text.contains("guard") && text.contains("assign"),"{text}");
            assert_eq!(text.contains("move ") || text.contains("moving "),!copy);
        }
    }
}

#[test]
fn branch_exit_validates_the_input_and_the_current_reference_separately() {
    let dir=tempfile::tempdir().unwrap();
    let (_,side)=render_with_census(dir.path(),"p4_direct_holders",true);
    let p=side["records"].as_array().unwrap().iter().find(|p|
        p["body"]==23 && p["witness"]=="Edge(bb0[3], bb1[0])" &&
        p["fact"]["holder"]["name"]=="r" && p["fact"]["boundary"]["Demand"]["branch"]==true).unwrap();
    for style in ["explain","brief"] {
        let text=p[style].as_str().unwrap();
        assert!(text.contains("incoming reference") && text.contains("current"),"{text}");
    }
}

#[test]
fn a_fallible_call_proves_success_and_error_separately(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"x10_existing_question_mark",true);
    let result=a["components"].as_array().unwrap().iter().find(|c|
        c["role"]=="CallResult" && c["at"]==json!([6,4]) && c["place"]["local"]==0).unwrap();
    let rec=&a["records"][result["proof"].as_u64().unwrap() as usize];
    assert_eq!(rec["fact"]["via"]["EarlyReturn"]["branch"],"bb1[1]");
    assert_eq!(rec["fact"]["via"]["EarlyReturn"]["residual"]["projection"],json!([{"downcast":1},{"field":0}]));
    assert_eq!(rec["witness"],"Edge(bb6[4], bb7[0])");
    assert_eq!(rec["arm"],"bb2[3] -> bb4[0]");
    assert!(rec["mark"].as_str().unwrap().contains("@L2:"));
    assert_eq!(rec["explain"],"If parsing fails, ? moves the error into the Err returned to the caller.");
    assert_eq!(rec["brief"],"On failure, ? moves the error into the returned Err.");
    assert!(a["records"].as_array().unwrap().iter().any(|x|x["arm"]=="bb2[3] -> bb5[0]" &&
        x["fact"]["dest"]["name"]=="n" && x["id"]!=rec["id"]));
    let (_,a)=render_with_census(d.path(),"c9_04_question_option",true);
    assert!(a["records"].as_array().unwrap().iter().any(|p|p["explain"]=="If the option is None, ? returns None to the caller."));
}

#[test]
fn a_nested_read_requires_the_reservation_explanation(){
    let d=tempfile::tempdir().unwrap();
    // A direct Copy of a field does not introduce an intervening
    // borrow-end record. Only the MIR use separates these phases.
    let (_,b)=render_source(d.path(),"field_read",
        "struct S { n: usize } impl S { fn set(&mut self,n:usize) {self.n=n;} } fn h(mut s:S){s.set(s.n);}",true);
    let phases=b["records"].as_array().unwrap();
    let from=phases.iter().find(|p|p["fact"]["kind"]=="Reserve").unwrap();
    let to=phases.iter().find(|p|p["fact"]["kind"]=="Activate").unwrap();
    assert_eq!(from["node"],to["node"]);
    assert!(from["phrase"].is_null() && to["phrase"].is_null());
    assert_eq!(from["explain"],"set reserves a mutable borrow of s. Until the call starts, you can read s.n, but another mutable borrow is blocked (requires mut on s).");
    assert_eq!(from["brief"],"set reserves a mutable borrow of s. You can still read s.n (requires mut on s).");
    let (_,a)=render_source(d.path(),"reservation_read",
        "fn f(mut v: Vec<usize>){ v.push(v.len()); }",true);
    let ps=a["records"].as_array().unwrap();
    let r=ps.iter().find(|p|p["fact"]["kind"]=="Reserve").unwrap();
    assert_eq!(r["explain"],"push reserves a mutable borrow of v. Until the call starts, v.len() can read v, but another mutable borrow is blocked (requires mut on v).");
    let call=ps.iter().find(|p|p["fact"]["kind"]=="Activate" && p["fact"]["loan"]==r["fact"]["loan"]).unwrap();
    assert!(call["phrase"].is_null());
    assert_eq!(r["brief"],"push reserves a mutable borrow of v. v.len() can still read v (requires mut on v).");
    assert!(r["evidence"].as_str().unwrap().contains("argument read"));
    let (_,other)=render_source(d.path(),"different_receiver",
        "fn f(mut v:Vec<usize>, other:Vec<usize>){ v.push(other.len()); }",true);
    let other=other["records"].as_array().unwrap();
    assert!(other.iter().filter(|p|p["fact"]["kind"]=="Reserve").all(|q|
        !q["evidence"].as_str().unwrap().contains("argument read") &&
        !q["explain"].as_str().unwrap().contains("can read")));
    assert!(ps.iter().any(|p|p["fact"]["kind"]=="Borrow" && p["fact"]["loan"]["source"]["name"]=="v"
        && p["fact"]["loan"]["kind"]=="Shared"));
}

#[test]
fn local_parameter_names_follow_the_declaration(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"local_names",
       "fn join(left:String,right:String){} fn g(a:String,b:String){join(b,a)}",true);
    for (name,slot,param) in [("b",1,"left"),("a",2,"right")] {
        let r=a["records"].as_array().unwrap().iter().find(|p|p["fact"]["kind"]=="Move"
            && p["fact"]["source"]["name"]==name && p["fact"]["to"]["Call"]["argument"]==slot).unwrap();
        assert!(r["explain"].as_str().unwrap().contains(&format!("{param} in join")));
    }
}

#[test]
fn empty_drop_mentions_only_the_borrow_that_dropck_needs(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c6_07_if_let_else_string");
    let e=rows.iter().find(|r|r["fact"]["kind"]=="NoPayload").unwrap();
    assert_eq!(e["fact"]["checked"],true);
    assert_eq!(e["drop_regions"],json!([]));
    assert_eq!(e["moved_string"],true);
    assert!(!e["explain"].as_str().unwrap().contains("counts a use"));
    assert!(e["explain"].as_str().unwrap().contains("String it held was moved out"));
    let (_,b)=render_source(d.path(),"empty_drop",
        include_str!("fixtures/tooltip/drop_live.rs"),true);
    let e=b["records"].as_array().unwrap().iter().find(|r|r["fact"]["kind"]=="NoPayload" &&
        r["fact"]["place"]["name"]=="e").unwrap();
    assert!(!e["drop_regions"].as_array().unwrap().is_empty());
    assert!(e["explain"].as_str().unwrap().contains("Borrow checking still counts a use"));
}

#[test]
fn moving_an_enum_field_is_definite_only_inside_the_arm(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c6_07_if_let_else_string");
    let selected=rows.iter().find(|p|p["mark"]=="name@L3-5:branch_line:full_privilege_uninit/side1").unwrap();
    let selected=assert_stroke_duplicate(&rows,selected,"/side1");
    assert_eq!(selected["fact"]["access"]["Partial"]["missing"]["id"]["local"],1);
    assert!(selected["explain"].as_str().unwrap().contains("was moved out"));
    let after=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with("name@L7-8:")).unwrap();
    assert_eq!(after["fact"]["access"]["PartMoved"]["missing"]["id"]["local"],1);
    assert!(after["explain"].as_str().unwrap().contains("may have been moved out"));
    assert_eq!(rows.iter().filter(|r|r["fact"]["kind"]=="PartTaken").count(),1);
    let before=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with("name@L2-3:")).unwrap();
    assert_eq!(before["fact"]["gap"]["movable"],false);
    let other=rows.iter().find(|p|p["mark"]=="name@L5-7:branch_line:full_privilege/side1").unwrap();
    let other=assert_stroke_duplicate(&rows,other,"/side1");
    assert_eq!(other["fact"]["gap"]["movable"],true);
    assert_eq!(other["fact"]["gap"]["writable"],false);
    assert_eq!(other["explain"],"name owns its Option.");
}

#[test]
fn a_return_in_another_arm_cannot_authorize_a_move(){
    // bb9[3] (return 0) and bb12[3] (fallthrough) share a closing
    // brace. Only bb12 reaches the call t.len(). Moving t after
    // drop(t.clone()) on that path is E0382.
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"exit_return_after_nested_if");
    let q=rows.iter().find(|p|p["mark"]=="t@L15-16:branch_line:full_privilege").unwrap();
    assert!(q["witness"].as_str().unwrap().contains("bb12[3]"));
    assert_ne!(q["fact"]["gap"]["movable"],true);
    assert!(!q["explain"].as_str().unwrap().contains("or move"));
}

#[test]
fn an_iterator_item_can_keep_a_reference_in_the_map(){
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(dir.path(),"c8_14_hashmap_entry",true);
    let records=a["records"].as_array().unwrap();
    let row=a["obligations"].as_array().unwrap().iter()
        .find(|o|o["role"]=="BorrowEnd" && o["c8"]["issue"]=="bb1[5]").unwrap();
    assert_eq!(row["effect"]["occurrence"]["at"],json!([15,4]));
    assert_eq!(row["effect"]["occurrence"]["successor"],json!([16,0]));
    assert_eq!(row["c8"]["unindexed_shared"],true);
    assert!(row["proof"].is_null());
    assert!(!records.iter().any(|p|p["mark"].as_str().unwrap().starts_with("text@L10:")));
    assert!(records.iter().any(|p|p["mark"]=="text@L6:dot:static_lend" &&
        p["explain"].as_str().unwrap().contains("last direct use")));
    assert!(records.iter().any(|p|p["mark"]=="text@L6:call:pass_by_static_reference" &&
        p["explain"].as_str().unwrap().contains("split_whitespace reborrows *text")));
    assert!(records.iter().any(|p|p["fact"]["kind"]=="End" &&
        p["fact"]["loan"]["issue"]=="bb9[5]" && p["fact"]["loan"]["kind"]=="Mutable"));
}

#[test]
fn a_named_immutable_return_copies_only_the_reference(){
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"c10_01_largest_generic");
    let r=rows.iter().find(|r|r["mark"]=="largest>caller@L8:arrow:copy").unwrap();
    assert_eq!(r["return_copy"],true);
    assert_eq!(r["fact"]["loan"]["issue"],"bb9[7]");
    assert_eq!(r["explain"],"Copy from largest to the return value.");
    for (fixture,field) in [("c10_02_generic_struct_method","self.x"),("c15_04_mybox_deref_coercion","self.0")]{
        let (_,other)=render(dir.path(),fixture);
        assert!(other.iter().any(|p|p["mark"]==format!("{field}>caller@L8:arrow:static_borrow") &&
            p["return_copy"].is_null() && p["fact"]["loan"]["source"]["name"]==field &&
            p["fact"]["loan"]["kind"]=="Shared"));
    }
}

#[test]
fn whole_stores_on_folded_arms_keep_their_two_definitions(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render(d.path(),"field_arms_lenders_siblings_1402");
    let p:Vec<_>=a.iter().filter(|p|p["mark"]=="f@L65:dot:acquire" && p["fact"]["kind"]=="Store").collect();
    assert_eq!(p.len(),2);
    for x in ["Point(At(bb5[2]))","Point(At(bb6[4]))"]{
        assert!(p.iter().any(|q|q["witness"]==x && q["fact"]["dest"]["id"]["local"]==5 && !q["arm"].is_null()));
    }
    let (_,b)=render(d.path(),"shared_column_let_new_binding");
    for (row,local) in [(14,3),(19,17)]{
        assert!(b.iter().any(|p|p["mark"]==format!("k@L{row}:dot:acquire") &&
            p["fact"]["dest"]["id"]["local"]==local && p["explain"].as_str().unwrap().contains("holds an i32")));
    }
}

#[test]
fn for_let_check_is_not_a_student_read(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"nested_arm_local_borrowed_1522");
    for row in [59,85]{
        let q=rows.iter().find(|p|p["mark"].as_str().unwrap().contains(&format!("@L{row}:dot")) &&
            p["fact"]["holder"]["name"]=="m" && p["fact"]["limit"]=="Unread").unwrap();
        assert!(q["explain"].as_str().unwrap().contains("no further direct uses"));
    }
    let (_,a)=render_source(d.path(),"real_use",
        "fn f(c:bool, s:String){let r=&s; if c {println!(\"{}\",r);}}",true);
    assert!(!a["records"].as_array().unwrap().iter().any(|p|p["fact"]["limit"]=="Unread" && p["fact"]["holder"]["name"]=="r"));
}

#[test]
fn parameter_scope_does_not_claim_the_loan_ends(){
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"borrow_through_aggregate_1340");
    for (name,row) in [("y",42),("z",45)]{
        let p=rows.iter().find(|p|p["mark"]==format!("{name}@L{row}:dot:ref_go_out_of_scope")).unwrap();
        assert_eq!(p["fact"]["parameter"],true);
        assert_eq!(p["explain"],format!("Parameter {name} goes out of scope when the function returns."));
    }
}

#[test]
fn a_raw_pointer_write_does_not_prove_an_alias(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"unsafe_raw_ptr");
    let p=rows.iter().find(|p|p["mark"]=="p@L13:dot:acquire").unwrap();
    assert_eq!(p["witness"],"Point(At(bb0[11]))");
    assert_eq!(p["fact"]["via"],"RawPointer");
    assert_eq!(p["explain"],"This writes through the raw pointer p.");
}

#[test]
fn a_joined_use_cannot_end_before_the_common_read(){
    // A is a SwitchInt and C is a use dominated by the opposite arm.
    // Both successors of the proposed boundary are still live because
    // every path reaches the read of *x on the last line.
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"join_live",r#"fn pick(x:&i32, choose:bool) {
    if choose { let first=*x; }
    let last=*x;
}"#,true);
    let ends:Vec<_>=a["records"].as_array().unwrap().iter().filter(|r|r["fact"]["kind"]=="CallerBoundary" &&
        r["fact"]["holder"]["name"]=="x").collect();
    assert_eq!(ends.len(),1);
    assert!(ends[0]["mark"].as_str().unwrap().contains("@L3:"));
    assert_ne!(ends[0]["fact"]["boundary"],"Both");
}

#[test]
fn the_selected_pattern_can_be_the_last_use_of_an_item(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"join_after_early_exit");
    let q=rows.iter().find(|p|p["fact"]["limit"]=="TestedLocal" &&
        p["witness"]=="Edge(bb11[0], bb14[0])").unwrap();
    assert_eq!(q["fact"]["holder"]["name"],"x");
    assert!(q["mark"].as_str().unwrap().contains("@L44:dot:"));
    assert!(rows.iter().any(|p|p["fact"]["kind"]=="LastUse" &&
        p["fact"]["holder"]["name"]=="x" && p["mark"].as_str().unwrap().contains("@L52:")));
}

#[test]
fn a_break_operand_needs_a_cut_inside_the_stroke(){
    // An exit from the continuing arm is not permission to move s
    // immediately before break s. The latter would be E0382.
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"loop_break_value_outer_var");
    let p=rows.iter().find(|p|p["mark"]=="s@L10-11:line:full_privilege").unwrap();
    assert_eq!(p["fact"]["access"],"Read");
    assert!(p["fact"]["gap"].is_null());
    // Readability alone must no longer be printed as a list.
    assert_eq!(p["explain"],"s owns its String.");
    assert!(!p["explain"].as_str().unwrap().contains("move"));
}

#[test]
fn a_temporary_formatting_borrow_is_over_in_the_following_gap(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c4_04_move_let_plain");
    let p=rows.iter().find(|p|p["mark"]=="s2@L4-5:line:full_privilege").unwrap();
    assert_eq!(p["fact"]["gap"]["movable"],true);
    assert_eq!(p["fact"]["gap"]["writable"],false);
    assert_eq!(p["explain"],"s2 owns its String.");
    let (_,rows)=render(d.path(),"c13_08_iter_mut");
    let p=rows.iter().find(|p|p["mark"]=="v@L6-7:line:full_privilege").unwrap();
    assert_eq!(p["fact"]["gap"]["movable"],true);
    assert_eq!(p["fact"]["gap"]["writable"],true);
}

#[test]
fn an_immutable_reborrow_blocks_writing_through_a_mutable_reference(){
    let d=tempfile::tempdir().unwrap();
    let source="fn see(s:&mut String) -> bool {\n    let r = s.as_str();\n    r.is_empty()\n}";
    let (_,a)=render_source(d.path(),"through_s",source,true);
    let row=a["records"].as_array().unwrap().iter().find(|p|p["mark"]=="s@L2-3:line:partial_privilege").unwrap();
    assert_eq!(row["shared_target"],0);
    assert!(row["explain"].as_str().unwrap().contains("can’t change *s"));
    for (use_expr,ok) in [("s.len();",true),("s.push('x');",false)]{
        let edited=source.replace("    r.is_empty()", &format!("    {use_expr}\n    r.is_empty()"));
        fs::write(d.path().join("edit.rs"),edited).unwrap();
        let check=Command::new("rustc").args(["--crate-type=lib","--emit=metadata","edit.rs"])
            .current_dir(d.path()).output().unwrap();
        let err=String::from_utf8_lossy(&check.stderr);
        assert_eq!(check.status.success(),ok,"{err}");
        if !ok{assert!(err.contains("E0502"),"{err}");}
    }
}

#[test]
fn the_restriction_on_an_option_at_the_fork_does_not_extend_past_the_merge() {
    let d = tempfile::tempdir().unwrap();
    let source = r#"fn length(opt: &mut Option<Box<String>>, flag: bool) -> usize {
    let view: Option<&str> = opt.as_deref().map(|s| s.as_str());
    let n = if flag {
        view.map_or(0, |s| s.len())
    } else {
        0
    };
    let _old = opt.replace(Box::new(String::from("next")));
    n
}"#;
    let (_, a) = render_source(d.path(), "option_at_fork", source, true);
    let rows = a["records"].as_array().unwrap();
    let row = rows.iter().find(|p| p["mark"]=="opt@L3-4:branch_line:partial_privilege").unwrap();
    assert_eq!(row["shared_target"], 0);
    assert_eq!(row["explain"], "When flag is true, *opt is immutably borrowed as this branch starts. You can’t change *opt through opt while that borrow lasts.");
}

#[test]
fn the_scope_after_a_while_let_is_on_the_common_exit() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "cons_walks_2026");
    let row = rows.iter().find(|r| r["mark"] == "cur@b10_p0@L14:dot:ref_go_out_of_scope").unwrap();
    assert_eq!(row["explain"], "cur goes out of scope.");
    assert!(row["evidence"].as_str().unwrap().contains("dominating every normal return"));
}

#[test]
fn member_value_uses_the_projected_type() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "skip_field_move_guards_1869");
    let row = rows.iter().find(|r| r["mark"]=="o@b10_p0.inner@L9:dot:acquire").unwrap();
    assert_eq!(row["result_type"], "I");
    assert_eq!(row["explain"], "o.inner now holds an I.");
}

#[test]
fn both_outcomes_of_a_let_else_account_for_the_drop_of_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let (_, audit) = render_with_census(dir.path(), "c6_08_let_else", true);
    let ends = audit["records"].as_array().unwrap().iter().filter(|r|
        r["mark"]=="s@L6:dot:owner_go_out_of_scope" && r["fact"]["kind"]=="NoPayload"
    ).collect::<Vec<_>>();
    assert_eq!(ends.len(),2);
    let some=ends.iter().find(|r|r["arm"]=="bb0[2] -> bb2[0]").unwrap();
    assert_eq!(some["cue"]["Enum"]["choice"]["Variant"], "Some");
    assert_eq!(some["witness"], "Point(At(bb4[1]))");
    assert_eq!(some["moved_string"], true);
    assert_eq!(some["phrase"]["Scope"]["Present"]["binding"]["id"]["local"], 3);
    assert_eq!(some["explain"], "Nothing is left to drop. If s matches Some(x), its String moved to x.");
    assert_eq!(some["brief"], "Nothing to drop. Some’s String moved to x.");
    let none=ends.iter().find(|r|r["arm"]=="bb0[2] -> bb1[0]").unwrap();
    assert_eq!(none["cue"]["Enum"]["choice"]["Variant"], "None");
    assert_eq!(none["witness"], "Point(At(bb5[0]))");
    assert_eq!(none["early_exits"], serde_json::json!([[3, false, "bb1[0]"]]));
    assert!(none["evidence"].as_str().unwrap().contains("fieldless None input"));
    assert_eq!(none["explain"], "If s was None, it held no String and the function returned at L3.");
    assert_eq!(none["brief"], "On None, the function returned at L3.");
    assert!(audit["records"].as_array().unwrap().iter().any(|r|
        r["mark"]==some["mark"] && r["body"]==some["body"] &&
        r["fact"]["kind"]=="StorageEnd" && r["witness"]=="Point(At(bb6[0]))" &&
        r["fact"]["place"]==some["fact"]["place"] && r["fact"]["place"]==none["fact"]["place"]
    ));
}

#[test]
fn the_return_place_receives_the_moved_closure_capture() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c13_02_fnonce_move_return");
    assert!(rows.iter().any(|r|r["explain"]=="Inside the closure, move from the captured s to the return value."));
}

#[test]
fn region_lifetimes_can_continue_after_the_borrow_checker_kills_a_loan() {
    let d = tempfile::tempdir().unwrap();
    for (program, via, issue, killed, end) in [
        ("cons_walks_2026","next","bb5[2]","bb5[6]","bb6[0]"),
        ("cursor_loop_match_2023","n","bb7[8]","bb7[14]","bb6[0]"),
        ("reborrow_outlives_repoint_1182","r","bb2[5]","bb2[11]","bb7[0]"),
        ("rtfix1_rt18_iter_mut_break_keep_ref","w","bb22[4]","bb22[11]","bb25[0]"),
        ("rtfix1_rt18_iter_mut_break_keep_ref","w","bb22[4]","bb22[11]","bb28[0]"),
        ("self_assign_mut_ref_1556","r","bb1[5]","bb1[6]","bb2[0]"),
        ("self_assign_mut_ref_1556","p.r","bb1[11]","bb1[12]","bb2[0]"),
    ] {
        let (_, records)=render(d.path(),program);
        let row=records.iter().find(|p| {
            let c=&p["fact"]["certificate"];
            p["fact"]["kind"]=="RegionEnd" && c["issue"]==issue && c["after"]==end && c["via"]["name"]==via
        }).unwrap_or_else(||panic!("missing later lifetime of {via} in {program} at {end}"));
        assert_eq!(row["fact"]["certificate"]["killed"],killed);
        assert_eq!(row["role"],"dot");
        for k in ["brief","explain"] {
            let s=row[k].as_str().unwrap();
            assert!(s.contains("inferred") && s.contains(via) && s.contains("ends here"),"{s}");
        }
        assert!(records.iter().any(|p|p["fact"]["kind"]=="End" && p["body"]==row["body"] &&
            p["fact"]["loan"]["issue"]==issue && p["witness"].as_str().unwrap().contains(killed)));
    }
}


#[test]
fn permissions_before_and_after_a_two_phase_receiver_activates(){
    let d=tempfile::tempdir().unwrap();
    for (file,owner,lo,hi,holder) in [
        ("c8_14_hashmap_entry","map",5,7,"count"),
        ("c13_11_sort_by_key_fnmut","list",2,4,"")
    ]{
        let (_,rows)=render(d.path(),file);
        let get=|line|rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with(&format!("{owner}@L{line}-"))).unwrap();
        let full=get(lo);
        assert_eq!(full["fact"]["gap"]["writable"],true);
        if owner=="map" {
            assert_eq!(full["fact"]["gap"]["movable"],false);
            assert_eq!(full["explain"],"map owns its HashMap.");
        }else{
            assert!(full["explain"].as_str().unwrap().contains("copy, borrow or change"));
        }
        let blocked=get(hi);
        assert_eq!(blocked["fact"]["access"],"ExclusiveLoan");
        assert!(blocked["evidence"].as_str().unwrap().contains("ActivatedAt"));
        if !holder.is_empty(){assert_eq!(blocked["fact"]["holder"]["name"],holder)}
    }
}

#[test]
fn readable_field_until_its_own_move(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"readable_field_until_its_own_move",r##"struct Q { a: String, b: String, c: u32, d: Vec<u8> }
pub fn f() -> usize {
    let q = Q { a: String::new(), b: String::new(), c: 3, d: vec![] };
    let a = q.a;
    let b = q.b;
    let n = q.d.len() + q.c as usize;
    n + a.len() + b.len()
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    let before=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with("q@L4-5:line")).unwrap();
    let after=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with("q@L5-6:line")).unwrap();
    assert!(before["explain"].as_str().unwrap().contains("q.b, q.c, and q.d"));
    assert_eq!(before["fact"]["readable_fields"][0]["name"],"q.b");
    assert_eq!(after["fact"]["readable_fields"][0]["name"],"q.c");
}

#[test]
fn the_store_after_consumption_goes_last(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"the_store_after_consumption_goes_last",r##"fn main() {
    let mut s = String::from("s");
    s = s + "t";
    s += "u";
    println!("{s}");
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    let on_dot=rows.iter().filter(|p|p["mark"].as_str().unwrap().starts_with("s@L3:dot")).collect::<Vec<_>>();
    assert_eq!(on_dot.len(),3);
    assert_eq!(on_dot[2]["fact"]["kind"],"CopyBehavior");
    assert_eq!(on_dot[2]["fact"]["copy"],false);
    assert_eq!(on_dot[0]["fact"]["kind"],"Consumed");
    assert_eq!(on_dot[0]["assignment_order"],0);
    assert_eq!(on_dot[1]["fact"]["kind"],"Store");
    assert!(on_dot[1]["fact"]["origin"]["StringAgain"]["assignment"]["Restored"].is_object());
}

#[test]
fn index_mut_updates_the_vector(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"index_mut_updates_the_vector",r##"fn main() {
    let mut v = vec![1, 2, 3];
    let last = v.len() - 1;
    v[last] = v[0];
    let r = &v[1..];
    println!("{:?}", r);
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    let write=rows.iter().find(|p|p["fact"]["kind"]=="IndirectWrite").unwrap();
    assert_eq!(write["witness"],"Point(At(bb7[2]))");
    assert!(write["mark"].as_str().unwrap().starts_with("v@L4:dot"));
    assert!(write["explain"].as_str().unwrap().contains("changes an element of v"));
}

#[test]
fn slice_write_reaches_unsized_array(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"slice_write_reaches_unsized_array",r##"fn main() {
    let mut a = [1, 2, 3];
    let (l, r) = a.split_at_mut(1);
    l[0] = r[0];
    println!("{:?}", a);
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    let write=rows.iter().find(|p|p["fact"]["kind"]=="IndirectWrite").unwrap();
    assert!(write["mark"].as_str().unwrap().starts_with("a@L4:dot"));
    assert_eq!(write["fact"]["via"]["Indexed"]["name"],"l");
    assert_eq!(write["witness"],"Point(At(bb3[0]))");
}

#[test]
fn either_owner_may_be_borrowed_at_the_join(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"either_owner_may_be_borrowed_at_the_join",r##"fn main() {
    let a = vec![1];
    let b = vec![2];
    let c = if a.len() > b.len() { &a } else { &b };
    println!("{:?}", c);
    let d = a;
    println!("{:?} {:?}", d, b);
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    for v in ["a","b"]{
        let q=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with(&format!("{v}@L4-5:line"))).unwrap();
        let k=&q["fact"]["access"]["Constraint"];
        assert_eq!(k["target"]["name"],v);
        assert_eq!(k["line"],4);
        assert_eq!(k["mutable"],false);
        assert!(q["explain"].as_str().unwrap().contains("can’t move"));
    }
}

#[test]
fn a_field_loan_excludes_the_whole_and_the_borrowed_field(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_source(d.path(),"a_field_loan_excludes_the_whole_and_the_borrowed_field",r##"struct P { a: String, b: String }
fn main() {
    let mut p = P { a: String::from("a"), b: String::from("b") };
    let ra = &mut p.a;
    let rb = &p.b;
    ra.push_str(rb);
    let x = p.a;
    p.a = String::from("new");
    println!("{x} {}", p.a);
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    for prefix in ["p@L4-","p.a@L4-"]{
        let q=rows.iter().find(|p|p["mark"].as_str().unwrap().starts_with(prefix)).unwrap();
        assert_eq!(q["fact"]["access"],"ExclusiveLoan");
        assert_eq!(q["exclusive"]["name"],"p.a");
        assert_eq!(q["fact"]["holder"]["name"],"ra");
    }
}

#[test]
fn the_latch_is_not_the_break_exit(){
    let d=tempfile::tempdir().unwrap();
    let (svg,a)=render_source(d.path(),"the_latch_is_not_the_break_exit",r##"// The two continuing arms restore the value before the next iteration.
enum Phase {
    Start(String),
    Middle(String),
    Finish(String),
}

fn drive(mut phase: Phase) -> String {
    loop {
        match phase {
            Phase::Start(mut s) => {
                s.push_str("->mid");
                phase = Phase::Middle(s);
            }
            Phase::Middle(mut s) => {
                s.push_str("->fin");
                phase = Phase::Finish(s);
            }
            Phase::Finish(s) => break s,
        }
    }
}

fn main() {
    let _ = drive(Phase::Start(String::from("go")));
}
"##,true);
    let rows=a["records"].as_array().unwrap();
    let inside=rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with("phase@L20-21:line:")).unwrap();
    let outside=rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with("phase@L21-22:line:")).unwrap();
    assert_eq!(inside["fact"]["access"]["LoopBack"]["head"],1);
    assert_eq!(inside["fact"]["span"]["samples"],2);
    assert!(inside["explain"].as_str().unwrap().contains("initialized"));
    assert_eq!(outside["fact"]["access"]["Partial"]["missing"]["name"],"the Finish part of phase");
    assert_eq!(outside["label"],"After the loop, ");
    let doc=Document::parse(&svg).unwrap();
    // Both the stroke and its own hover must switch at the brace.
    for (record,state,word) in [
        (inside,"full_privilege","initialized"),
        (outside,"full_privilege_uninit","Finish part"),
    ] {
        let node=doc.descendants().find(|n| n.attribute("data-rv-id")==record["mark"].as_str()).unwrap();
        assert_eq!(node.attribute("data-rv-state"),Some(state));
        for attr in [replay::TEXT,replay::BRIEF] {
            assert!(node.attribute(attr).unwrap().contains(word));
        }
    }
}

#[test]
fn one_copy_explanation_for_each_concrete_type(){
    let d=tempfile::tempdir().unwrap();
    for file in ["c5_05_tuple_struct","c5_06_method_mut_self"] {
        let (_,rows)=render(d.path(),file);
        assert!(!rows.iter().any(|r| r["fact"]["kind"]=="CopyBehavior" && r["fact"]["origin"]=="Store"));
    }
    for (file,name,ty,kind,copy) in [
        ("c4_04_move_let_plain","s1","String","Consumed",false),

        ("c6_03_plus_one","five","Option","Copy",true),
    ]{
        let (_,rows)=render(d.path(),file);
        let records=rows.iter().filter(|r|r["fact"]["kind"]=="CopyBehavior" &&
            r["fact"]["ty"]==ty && r["fact"]["subject"]["name"]==name).collect::<Vec<_>>();
        assert_eq!(records.len(),1,"{file}");
        let x=records[0];
        assert_eq!(x["fact"]["copy"],copy);
        assert_eq!(x["fact"]["origin"],kind);
        assert!(rows.iter().any(|p|p["fact"]["kind"]==kind && p["node"]==x["node"] &&
            p["witness"]==x["witness"] && p["body"]==x["body"]));
    }
}


#[test]
fn shadowing_hides_a_distinct_binding_without_replacing_it(){
    let d=tempfile::tempdir().unwrap();
    for (name,different) in [
        ("m_01_shadow_type_change",true),
        ("m_02_shadow_inner_block",false),
        ("x11_existing_shadowing_basic",false),
    ]{
        let (_,rows)=render(d.path(),name);
        let s=rows.iter().find(|r|r["fact"]["kind"]=="Shadow").unwrap();
        let f=&s["fact"];
        assert_ne!(f["prior"]["id"]["local"],f["dest"]["id"]["local"]);
        assert_eq!(f["retained"],true);
        assert_eq!(f["different"],different);
        if different{
            assert!(rows.iter().any(|p|p["fact"]["kind"]=="ReferenceType" && p["fact"]["place"]["name"]=="spaces" &&
                p["mark"]=="spaces@L2-3:line:partial_privilege"))
        }else{
            assert!(rows.iter().any(|p|p["fact"]["kind"]=="Drop" && p["fact"]["place"]==f["prior"]));
        }
    }
}

#[test]
fn a_whole_move_is_announced_only_at_the_last_clear_gap(){
    let dir=tempfile::tempdir().unwrap();
    let (_,r)=render(dir.path(),"c4_04_move_let_plain");
    let moves=r.iter().filter(|q|q["next_move"].is_array()).collect::<Vec<_>>();
    assert_eq!(moves.len(),1);
    let before=moves[0];
    assert_eq!(before["fact"]["place"]["name"],"s1");
    assert_eq!(before["next_move"][0],3);
    assert_eq!(before["next_move"][1]["name"],"s2");
    assert!(before["explain"].as_str().unwrap().contains("until it moves to s2 on L3"));
    let q=r.iter().find(|q|q["phrase"]=="NonCopyMove").unwrap();
    let reason=r.iter().find(|q|q["phrase"]=="NonCopyReason").unwrap();
    assert_eq!(q["node"],reason["node"]);
    assert_eq!(q["witness"],format!("Point(At({}))",before["next_move"][2].as_str().unwrap()));
    assert_eq!(format!("{} {}",reason["explain"].as_str().unwrap(),q["explain"].as_str().unwrap()),
        "String isn’t Copy, so s1’s value moves to s2. You can’t use s1 after this.");
    assert_eq!(q["range"][0].as_u64().unwrap(),reason["range"][1].as_u64().unwrap()+1);
}

#[test]
fn signed_type_is_named_on_the_stroke_in_both_styles() {
    // _1 = const 7_i32 and _6 = copy ((_2 as Continue).0: i32).
    for (fixture, brief) in [
        ("c6_10_match_guard", "n holds an i32."),
        ("c9_07_question_result_string", "n holds an i32 here."),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, records) = render(dir.path(), fixture);
        let doc = Document::parse(&svg).unwrap();
        assert_eq!(replay::audit(&doc, &svg, &records, &records), Ok(()));
        let mut marks = doc.descendants().filter(|e| {
            e.attribute("data-rv-id") == Some("n@L2-3:line:full_privilege")
        });
        let line = marks.next().unwrap();
        assert!(marks.next().is_none());
        assert_eq!(line.attribute(replay::TEXT), Some("n holds an i32 here."));
        assert_eq!(line.attribute(replay::BRIEF), Some(brief));
    }
}

#[test]
fn loop_scalar_has_a_type_even_without_a_complete_permission_list(){
    let dir=tempfile::tempdir().unwrap();
    let (_,r)=render(dir.path(),"m_14_while_counter");
    assert!(r.iter().any(|q|q["explain"]=="number holds an i32 here." && q["fact"]["gap"].is_null()));
}

#[test]
fn the_closure_callers_normal_successor_stays_required() {
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"move_evaluation_review",true);
    // The caller has a return edge even when the local closure always
    // panics. A use after consume(v) on that edge produces E0382.
    for line in [38,43] {
        let at=format!("@L{line}:dot:move");
        let r=a["records"].as_array().unwrap().iter().find(|r|
            r["fact"]["kind"]=="Consumed" && r["fact"]["source"]["name"]=="v" &&
            r["mark"].as_str().is_some_and(|s|s.contains(&at))).unwrap();
        assert!(r["explain"].as_str().unwrap().contains("can’t use v"));
        assert!(a["obligations"].as_array().unwrap().iter().any(|o|
            o["proof"]==r["id"] && o["role"]=="Consumed" && o["disposition"]=="stated"));
    }
    for row in a["obligations"].as_array().unwrap(){
        assert!(matches!(row["disposition"].as_str(),Some("stated"|"C1"|"C2"|"C3"|"C4"|"C5"|"C6"|"C7"|"C8")));
    }
}

#[test]
fn occupancy_does_not_advertise_a_permission() {
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c5_06_method_mut_self");
    for (mark,text) in [
        ("self@L6-7","self holds a mutable reference here."),
        ("c@L12-13","c owns its Counter."),
        ("c.n@L13-14","c.n holds a u32 here."),
    ] {
        let row=rows.iter().find(|r| r["mark"].as_str().is_some_and(|s|s.starts_with(mark))
            && r["fact"]["kind"]=="Access").unwrap();
        assert_eq!(row["explain"],text);
        assert!(row["fact"]["gap"].is_null());
    }
}

#[test]
fn a_field_write_through_self_has_a_plain_label_inside_the_same_box() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, proof) = render(dir.path(), "c5_06_method_mut_self");
    let doc = Document::parse(&svg).unwrap();
    let header = |name: &str| doc.descendants().find(|n|
        n.attribute("data-rv-kind") == Some("header") && n.attribute("data-rv-var") == Some(name)
    ).unwrap();
    let field = header("self.n");
    assert_eq!(field.text(), Some("self.n"));
    assert_eq!(field.children().count(), 1);
    let attr = |n: roxmltree::Node<'_, '_>, k: &str| n.attribute(k).unwrap().parse::<i32>().unwrap();
    assert!(doc.descendants().any(|n| n.has_tag_name("rect") &&
        attr(n,"y")+20==attr(field,"y") && attr(n,"x")<attr(header("self"),"x") &&
        attr(field,"x")<attr(n,"x")+attr(n,"width")));
    assert!(proof.iter().any(|r| r["mark"]=="self.n@L7:dot:duplicate+acquire" &&
        r["explain"]=="This assignment writes a new value to self.n."));
    let (plain, _) = render(dir.path(),"c5_09_can_hold");
    assert!(!Document::parse(&plain).unwrap().descendants().any(|n|n.has_tag_name("rect")));
}

#[test]
fn update_fields_have_independent_borrows_and_carry_their_own_transfers() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, proof) = render(dir.path(), "c5_04_struct_update");
    let doc = Document::parse(&svg).unwrap();
    let headers = doc.descendants().filter(|n|n.attribute("data-rv-kind")==Some("header"))
        .filter_map(|n|n.attribute("data-rv-var")).collect::<BTreeSet<_>>();
    for name in ["user2.active","user2.username"] {
        assert!(headers.contains(name));
        assert!(proof.iter().any(|r| r["fact"]["kind"]=="Borrow" &&
            r["fact"]["loan"]["source"]["name"]==name &&
            r["mark"].as_str().unwrap().starts_with(&format!("{name}@L17:"))));
    }
    assert!(headers.contains("user2.email"));
    assert!(proof.iter().any(|r|r["mark"]=="String::from>user2.email@L14:arrow:move" &&
        r["explain"]=="The value returned by String::from moves to user2.email."));
    assert!(proof.iter().any(|r|r["explain"].as_str().unwrap().contains("read user1.active and user1.email")));
}

#[test]
fn static_borrow_in_an_unreachable_arm_still_restricts_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (_, proof) = render(dir.path(), "rv3_part_loan_titles");
    for subject in ["p@b20_p2","p@b20_p2.0"] {
        assert!(proof.iter().any(|r|r["mark"]==format!("{subject}@L27-28:line:partial_privilege")
            && r["explain"].as_str().unwrap().contains("unreachable arm")
            && r["brief"].as_str().unwrap().contains("p.0")));
    }
}

#[test]
fn a_box_field_survives_whole_struct_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "known_bugs/1711_struct_inner_moves");
    assert!(records.iter().any(|r|r["fact"]["kind"]=="Handoff" &&
        r["explain"]=="Moving the whole value carries the value from *next.q into *p.q." &&
        r["evidence"].as_str().unwrap().contains("_6 = move _2")));
}

#[test]
fn arm_entry_is_a_separate_move_and_borrow_check() {
    let d = tempfile::tempdir().unwrap();
    let name = "branch_holder_lenders_1404";
    let (_, rows) = render(d.path(), name);
    let mut arm = rows.iter().filter(|r| r["mark"].as_str().unwrap().starts_with("m1@L33-34:branch_line"));
    assert!(arm.any(|r| r["fact"]["access"]["Contact"]["line"]==31 &&
        r["explain"].as_str().unwrap().contains("can’t move")));
    let src = include_str!("../../rustviz-plugin/tests/branch_holder_lenders_1404.rs");
    for (pattern, result, ok) in [("Some(x)", "x", false), ("None", "&s2", true)] {
        let expr = format!("One {{ a: {result} }}");
        let edited = src.replace(&format!("{pattern} => {expr},"),
            &format!("{pattern} => {{ std::hint::black_box(m1); {expr} }},"));
        assert_ne!(src, edited);
        fs::write(d.path().join("arm.rs"), edited).unwrap();
        let check = Command::new("rustc").args(["--edition=2021", "--emit=metadata", "arm.rs"])
            .current_dir(d.path()).output().unwrap();
        let err = String::from_utf8_lossy(&check.stderr);
        assert_eq!(check.status.success(), ok, "{err}");
        if !ok { assert!(err.contains("E0505"), "{err}"); }
    }
}

#[test]
fn a_discarded_place_can_still_need_the_reference() {
    let d = tempfile::tempdir().unwrap();
    let (_, report) = render_source(d.path(), "wildcard",
        "fn f(a: (String,)) {\n let r = &a;\n let _ = r.0;\n}", true);
    let rows = report["records"].as_array().unwrap();
    let r=rows.iter().find(|r| r["fact"]["limit"]=="Mention").unwrap();
    assert_eq!(r["fact"]["holder"]["name"],"r");
    assert!(r["mark"].as_str().unwrap().starts_with("r@L3:dot:"));
    assert!(r["explain"].as_str().unwrap().contains("last direct use of r"));
    for (body, error) in [
        ("let mut a=(String::new(),); let r=&a; a.0.push('a'); let _=r.0;", Some("E0502")),
        ("let mut a=1; let r=&a; a+=1; let _=*r;", Some("E0506")),
        ("let a=String::new(); drop(a); let _=a;", None),
        ("let mut a=(String::new(),); let r=&a; let _=r.0; a.0.push('a');", None),
    ] {
        fs::write(d.path().join("wild.rs"),format!("fn f() {{ {body} }}")).unwrap();
        let result=Command::new("rustc").args(["--edition=2024","--crate-type=lib","--emit=metadata","wild.rs"])
            .current_dir(d.path()).output().unwrap();
        let err=String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.success(),error.is_none(),"{err}");
        if let Some(expected)=error { assert!(err.contains(expected),"{err}"); }
    }
    let (_, a)=render_source(d.path(),"later",
        "fn f(a:(String,)){let r=&a; let _=r.0; drop(r); let _=a;}",true);
    assert!(!a["records"].as_array().unwrap().iter().any(|p|p["fact"]["limit"]=="Mention"));
}

#[test]
fn unread_call_result_needs_the_normal_return_edge() {
    let d=tempfile::tempdir().unwrap();
    let (_, rows)=render(d.path(),"edition2024/progen_1906_1127_45_event_on_dead_column");
    let m=rows.iter().find(|p|p["fact"]["limit"]=="UnreadResult" && p["fact"]["holder"]["name"]=="m2").unwrap();
    assert_eq!(m["witness"],"Edge(bb10[1], bb11[0])");
    assert_eq!(m["mark"],"m2@L10:dot:acquire+loan_end");
    assert!(m["brief"].as_str().unwrap().contains("unused"));
    let (_, a)=render_source(d.path(),"later",
        "fn get(s:&str)->&str{s} fn f(s:String,b:bool){let r=get(&s); if b {println!(\"{r}\");}}",true);
    assert!(!a["records"].as_array().unwrap().iter().any(|p|p["fact"]["limit"]=="UnreadResult" && p["fact"]["holder"]["name"]=="r"));
}

#[test]
fn mutable_receiver_access_stops_at_the_last_use() {
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c5_06_method_mut_self");
    for (lines,text) in [("6-7","You can read and change self.n through self here."),
        ("7-8","The function has finished using self directly. The self.n column continues until self goes out of scope.")] {
        let mark=format!("self.n@L{lines}:line:full_privilege");
        let row = rows.iter().find(|r|r["mark"]==mark && r["explain"]==text).unwrap();
        if lines == "7-8" {
            assert_eq!(row["brief"], "self.n stays on the diagram past the last direct use of self.");
            assert_eq!(row["fact"]["kind"], "Access");
        }
    }
    let src=include_str!("../../rustviz-plugin/tests/book/c5_06_method_mut_self.rs");
    let edit=src.replace("self.n += 1;", "let _old=self.n; self.n=1; self.n+=1;");
    assert_ne!(src,edit);
    fs::write(d.path().join("entry.rs"),edit).unwrap();
    assert!(Command::new("rustc").args(["--edition=2024","--emit=metadata","entry.rs"])
        .current_dir(d.path()).status().unwrap().success());
}

#[test]
fn temporary_loan_is_distinct_from_the_cell_loan() {
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"c15_07_refcell_borrow_mut");
    // bb4[9] returns _9. DerefMut borrows _9 at bb5[0]. The
    // reference is dead on push's return, before the drop in bb7.
    for (issue,from,to,use_,kind,drop) in [
        ("bb5[0]","bb6[3]","bb7[0]","push","Mutable","bb7[1]"),
        ("bb9[0]","bb10[3]","bb11[0]","len","Shared","bb14[2]"),
    ] {
        let record=rows.iter().find(|p|p["interval"]["issue"]==issue).unwrap();
        let h=&record["interval"];
        assert_eq!(h["loan"]["source"]["id"],record["fact"]["dest"]["id"]);
        assert_eq!(h["loan"]["kind"],kind);
        assert_eq!(h["from"],from);
        assert_eq!(h["to"],to);
        assert_eq!(h["limit"]["Guard"]["call"],use_);
        assert!(rows.iter().any(|p|p["fact"]["kind"]=="End" &&
            p["witness"].as_str().unwrap().starts_with(&format!("Edge({drop},")) &&
            p["fact"]["loan"]["index"]!=h["loan"]["index"]));
        for style in ["explain","brief"] {
            assert!(record[style].as_str().unwrap().contains(&format!("borrow ends when {use_} returns.")));
        }
    }
    let (_,rows)=render(dir.path(),"x05_refcell_deref_assign");
    let write=rows.iter().find(|p|p["interval"]["issue"]=="bb2[0]").unwrap();
    assert_eq!(write["interval"]["from"],"bb4[0]");
    assert_eq!(write["interval"]["to"],"bb4[1]");
    assert!(write["brief"].as_str().unwrap().contains("ends after the write."));
}

#[test]
fn a_match_read_and_an_unindexed_payload_region_have_distinct_compiler_witnesses() {
    let dir=tempfile::tempdir().unwrap();
    // bb1[0] switchInt(copy _1) -> [0:bb3,otherwise:bb2].
    let (_,rows)=render(dir.path(),"c6_10_match_guard");
    let test=rows.iter().find(|p|p["fact"]["kind"]=="TestRead" && p["witness"]=="Point(At(bb1[0]))").unwrap();
    assert!(test["mark"].as_str().unwrap().starts_with("n@L3:dot:"));
    assert_eq!(test["fact"]["source"]["id"],json!({"local":1,"projection":[]}));
    assert!(test["brief"].as_str().unwrap().contains("copies n"));
    // _6 = &'?7 (((*_4) as Some).0). NLL ends before bb9.
    let (_,rows)=render(dir.path(),"c6_05_match_on_ref");
    let p=rows.iter().find(|p|p["interval"]["limit"]["Payload"].is_object()).unwrap();
    assert_eq!(p["interval"]["loan"]["region"],7);
    assert!(p["interval"]["loan"]["index"].is_null());
    assert_eq!(p["interval"]["loan"]["source"]["id"]["projection"],json!(["deref",{"downcast":1},{"field":0}]));
    assert_eq!(p["interval"]["from"],"bb8[4]");
    assert_eq!(p["interval"]["to"],"bb9[0]");
    assert!(p["explain"].as_str().unwrap().contains("opt’s Some variant"));
}

#[test]
fn hidden_format_and_assertion_loans_are_not_a_second_lesson() {
    let dir=tempfile::tempdir().unwrap();
    for fixture in ["c5_11_derive_debug","c13_10_iter_next","c10_03_trait_impl"] {
        let (_,rows)=render(dir.path(),fixture);
        for r in rows {
            assert!(r["interval"].is_null());
            assert!(!r["explain"].as_str().unwrap().contains("ends on success"));
            if r["fact"]["kind"]=="MacroInput" && r["fact"]["producer"]=="next" {
                assert_eq!(r["brief"],"assert_eq! compares next’s result by immutable reference on the left.");
            }
        }
    }
}

#[test]
fn indexed_replacement_drops_the_old_resource() {
    let dir=tempfile::tempdir().unwrap();
    let (_,a)=render_source(dir.path(),"indexed_replacement",r#"fn main(){
    let mut v=vec![String::from("old")];
    let new=String::from("new");
    v[0]=new;
}
"#,true);
    let rows=a["records"].as_array().unwrap();
    let p=rows.iter().find(|p|p["fact"]["via"]["ReplacedElement"].is_object()).unwrap();
    let element=&p["fact"]["via"]["ReplacedElement"];
    assert!(element["block"].is_number());
    assert_eq!(p["route"][2],element["drop"]);
    assert_eq!(p["route"].as_array().unwrap().len(),4);
    assert!(p["mark"].as_str().unwrap().starts_with("v@L4:dot"));
    assert_eq!(p["explain"],"Indexing returns a mutable reference to v[0]. Rust drops the old element of v before storing the new one.");
    assert!(p["brief"].as_str().unwrap().contains("before replacing it"));
}

#[test]
fn iterator_pair_distinguishes_copy_from_copy_through_a_reference(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render(d.path(),"c4_07_first_word_loop");
    for (dest,n,through) in [("i",0,false),("item",1,true)]{
        let r=a.iter().find(|p|p["fact"]["kind"]=="Store" && p["fact"]["dest"]["name"]==dest).unwrap();
        let receipt=&r["fact"]["stored"];
        assert_eq!(receipt["source"]["Payload"]["pair"],json!([n,through]));
        assert_eq!(receipt["mode"],"Copy");
        assert_eq!(receipt["input"]["projection"][2]["field"],n);
        assert_eq!(receipt["input"]["projection"][3]=="deref",through);
        assert_eq!(r["explain"].as_str().unwrap().contains("points to"),through);
        assert_eq!(r["brief"].as_str().unwrap().contains("points to"),through);
    }
}

#[test]
fn loop_component_move_after_the_index_copy() {
    // Body 12. bb6[6] returns _11. bb10[1] copies Some.0.0 into _16,
    // bb10[3] moves Some.0.1 (&mut i32) into _17. The latter is not Copy.
    check("adapter_loops_on_mut_1066", &[
        ("i@b12_p1@L32:dot:", "i now holds the usize copied from the pair’s first field.",
            "i gets the usize copied from the pair’s first field."),
        ("e@b12_p1@L32:dot:", "e now holds the mutable reference moved from the pair’s second field.",
            "e gets the mutable reference moved from the pair’s second field."),
    ], &["e gets the mutable reference copied from"]);
}

#[test]
fn loop_component_second_read_after_moving_the_other_field() {
    // Body 8. bb12[1] takes _16.Some.0.0 (&mut i32) by move.
    // bb12[3] can still copy _16.Some.0.1 (&i32) into _22.
    check("adapter_loops_on_mut_1066", &[
        ("x@b8_p0@L8:dot:", "x now holds the mutable reference moved from the pair’s first field.",
            "x gets the mutable reference moved from the pair’s first field."),
        ("y@b8_p0@L8:dot:", "y now holds the immutable reference copied from the pair’s second field.",
            "y gets the immutable reference copied from the pair’s second field."),
    ], &[]);
}

#[test]
fn loop_component_nested_pair_uses_both_indices() {
    // bb40[3] copies _50.Some.0.1.0 to _56. bb40[5] moves
    // _50.Some.0.1.1 to _57. The outer field is 1 on both.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"for_tuple_pattern_move");
    for (mark, at, field, mode, text, brief) in [
        ("n@L9:dot:", "bb40[3]", 0, "Copy",
            "n now holds the i32 copied from the first field of the pair’s second field.",
            "n gets the i32 copied from the first field of the pair’s second field."),
        ("s@L9:dot:", "bb40[5]", 1, "Move",
            "s now owns the String moved from the second field of the pair’s second field.",
            "s gets the String moved from the second field of the pair’s second field."),
    ] {
        let r=rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with(mark)
            && r["fact"]["kind"]=="Store").unwrap();
        assert_eq!(r["route"],json!(["bb36[6]",at]));
        let stored=&r["fact"]["stored"];
        assert_eq!(stored["mode"],mode);
        assert_eq!(stored["input"],json!({"local":50,"projection":[
            {"downcast":1},{"field":0},{"field":1},{"field":field}]}));
        let payload=&stored["source"]["Payload"];
        assert_eq!(payload["nested"],json!([1,field]));
        assert_eq!(payload["selected"],stored["input"]);
        assert_eq!(payload["leg"],"bb40[0]");
        assert_eq!(r["explain"],format!("On each pass, {text}"));
        assert_eq!(r["brief"],format!("On each pass, {brief}"));
    }
}

#[test]
fn loop_component_reads_the_pointee() {
    // bb9[1] _18 = copy (*((_13 as Some).0: &i32)).
    check("shared_iter_loop_1081", &[("item@L25:dot:",
        "item now holds the i32 copied through the iterator’s next reference.",
        "item gets the i32 copied through the iterator’s next reference.")], &[]);
}

#[test]
fn loop_component_owned_string_from_enumerate() {
    // bb34[3] _37 = move (((_31 as Some).0).1: String).
    check("for_element_move_forms", &[("w@b4_p1@L13:dot:",
        "w now owns the String moved from the pair’s second field.",
        "w gets the String moved from the pair’s second field.")], &[]);
}

#[test]
fn explicit_mutable_input_has_its_own_hidden_activation_and_visible_return(){
    let d=tempfile::tempdir().unwrap();
    let (_,a)=render_with_census(d.path(),"c4_13_change_then_use",true);
    let rows=a["records"].as_array().unwrap();
    let n=rows.iter().position(|p|p["phrase"]["Input"]["callee"]=="change").unwrap();
    assert_eq!(rows[n]["fact"]["loan"]["issue"],"bb1[4]");
    assert_eq!(rows[n]["phrase"]["Input"]["reserve"],"bb1[5]");
    assert_eq!(rows[n]["phrase"]["Input"]["activation"],"bb1[6]");
    assert_ne!(rows[n]["phrase"]["Input"]["loan"],rows[n]["fact"]["loan"]["index"]);
    assert_eq!(rows[n]["explain"],"change borrows s mutably (requires mut on s)");
    assert_eq!(rows[n+1]["witness"],"Edge(bb1[6], bb2[0])");
    assert_eq!(rows[n+1]["phrase"],"Finish");
    assert_eq!(rows[n+1]["mark"],rows[n]["mark"]);
    assert_eq!(rows[n+1]["fact"]["loan"],rows[n]["fact"]["loan"]);
}

#[test]
fn distinguish_nested_constructor_arguments_at_each_box_call() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c15_02_cons_list");
    let pick=|variant:&str| rows.iter().find(|p| p["fact"]["kind"]=="Constructed" &&
        p["fact"]["variant"]==variant).unwrap();
    let (inner,outer)=(pick("Nil"),pick("Cons"));
    assert_ne!(inner["node"],outer["node"]);
    for (p,at,label) in [(inner,"bb0[6]","Nil"),(outer,"bb2[1]","Cons(…)")]{
        assert_eq!(p["fact"]["passed"]["at"],at);
        assert_eq!(p["fact"]["passed"]["argument"],1);
        assert_eq!(p["witness"],format!("Point(At({at}))"));
        assert!(p["mark"].as_str().unwrap().contains(":fn:call"));
        for style in ["brief","explain"] {
            if label=="Nil"{
                assert_eq!(p[style],format!("Box::new receives {label}."));
            }else{
                assert_eq!(p[style],"which moves into the outer Box::new.");
                assert!(rows.iter().any(|q|q["node"]==p["node"] && q["phrase"]=="PackedValue" &&
                    q[style]=="The inner Box moves into Cons(…),"));
            }
        }
    }
}

#[test]
fn macro_arguments_and_results_resolve_to_specific_places() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c5_12_dbg_macro");
    let field = rows.iter().find(|p| p["fact"]["origin"]["Aggregate"]["expanded"]["mac"]=="dbg").unwrap();
    let supplied = &field["fact"]["origin"]["Aggregate"]["expanded"];
    assert_eq!(supplied["name"],"width");
    assert_eq!(supplied["produce"],"bb4[9]");
    assert_eq!(supplied["index"],0);
    assert_eq!(field["witness"],"Point(At(bb4[12]))");
    assert!(rows.iter().any(|p|p["fact"]["usage"]["MacroTuple"]["pack"]=="bb4[20]"
        && p["fact"]["loan"]["issue"]=="bb4[19]" && p["explain"]=="dbg! receives an immutable reference to rect1."));
    let (_, rows) = render(dir.path(), "x09_static_item");
    assert!(rows.iter().any(|p|p["fact"]["kind"]=="StaticCopy"
        && p["fact"]["initialized"]==3 && p["fact"]["item"]=="GREETING"
        && p["phrase"]=="StaticSource" && p["explain"]=="g now holds a copy"));
}

#[test]
fn result_mentions_only_the_actual_empty_constructor_or_closure() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "c6_03_plus_one");
    let calls = rows.iter().filter(|p| p["fact"]["kind"]=="Result" && p["fact"]["callee"]=="plus_one").collect::<Vec<_>>();
    assert_eq!(calls.len(),2);
    assert_eq!(calls.iter().filter(|p|p["supplied"].is_null()).count(),1);
    assert!(calls.iter().any(|p|p["supplied"]["variant"][2]=="None" &&
        p["supplied"]["argument"]==1 && p["explain"]=="none receives the value returned by plus_one(None)."));
    let (_, rows) = render(dir.path(), "c9_08_unwrap_or_else");
    assert!(rows.iter().any(|p|p["supplied"]["argument"]==2 && p["supplied"]["closure"].is_u64() &&
        p["explain"].as_str().unwrap().contains("closure that captures nothing")));
}

#[test]
fn shared_drop_is_definite_only_on_the_initialized_exit() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "vfix6_exit_drop_after_short_circuit");
    for (arm, name) in [
        ("When c is true", "t"),
        ("When c is false", "u"),
        ("When c is true", "s"),
        ("When a is false", "n"),
        ("When a is true and b is true", "n"),
    ] {
        let p = rows.iter().find(|p| p["explain"]==format!("{arm}, {name}’s resource is dropped when the function returns.")).unwrap();
        assert_eq!(p["definite_drop"],true);
        assert_eq!(p["fact"]["flag"],true);
        assert!(!p["fact"]["exit"].is_null());
        assert_eq!(p["drop_suffix"],p["route"]);
        assert_eq!(p["brief"],format!("{arm}, {name} dropped on return."));
    }
    let (_, rows) = render(dir.path(), "call_arg_before_try_1195");
    assert!(rows.iter().any(|p| p["definite_drop"]==true && p["fact"]["place"]["name"]=="q"
        && p["explain"].as_str().unwrap().starts_with("When one ? succeeds and the next fails,")));
    let (svg, rows) = render(dir.path(), "exit_maybe_moved_1194");
    let exit=rows.iter().find(|p|p["fact"]["place"]["name"]=="t" &&
        p["fact"]["exit"]==json!([11,4]) && p["witness"]=="Point(At(bb22[1]))").unwrap();
    assert_eq!(exit["fact"]["flag"],true);
    assert!(exit["definite_drop"].is_null());
    assert_eq!(exit["explain"],"When ? takes the early exit, Rust checks a drop flag and drops t only if it still holds a value.");
    // at_try moves the success payload at bb10[2]. The old _2 may
    // have moved in bb2, so the check at bb13[1] still matters.
    let mark = "t@L25:dot:acquire+owner_drop_at_reassign+branch";
    let success = rows.iter().filter(|p| p["mark"] == mark).collect::<Vec<_>>();
    assert_eq!(success.len(), 4);
    for (p, (kind, at)) in success.iter().zip([
        ("Consumed", "bb10[2]"), ("Drop", "bb13[1]"), ("Store", "bb14[0]"), ("Handoff", "bb14[0]"),
    ]) {
        assert_eq!(p["fact"]["kind"], kind);
        assert_eq!(p["witness"], format!("Point(At({at}))"));
        assert_eq!(p["label"], "When ? succeeds, ");
    }
    assert_eq!(success[1]["fact"]["place"]["name"], "t");
    assert_eq!(success[1]["fact"]["flag"], true);
    assert!(success[1]["definite_drop"].is_null());
    assert_eq!(success[1]["explain"], "When ? succeeds, Rust checks a drop flag and drops t only if it still holds a value.");
    let doc = Document::parse(&svg).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(mark)).unwrap();
    assert_eq!(dot.attribute(replay::TEXT), Some("When ? succeeds, the value extracted by ? moves, leaving its old location empty. When ? succeeds, Rust checks a drop flag and drops t only if it still holds a value. When ? succeeds, t now owns a String. When ? succeeds, t receives the success value from ?."));
    assert_eq!(dot.attribute(replay::BRIEF), Some("When ? succeeds, move from the success payload of ?. Old location empty. When ? succeeds, t dropped if initialized. When ? succeeds, t owns a String. When ? succeeds, store the success value from ? in t."));
}

#[test]
fn both_scope_exits_prove_the_same_empty_product() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "issue_1909_sibling_move");
    let tp=rows.iter().filter(|p| p["fact"]["kind"]=="NoPayload" && p["fact"]["place"]["name"]=="tp").collect::<Vec<_>>();
    assert_eq!(tp.len(),4);
    for (ends, exit) in tp.chunks_exact(2).zip([8, 19]) {
        assert_ne!(ends[0]["witness"],ends[1]["witness"]);
        assert_eq!(ends[0]["node"],ends[1]["node"]);
        for (r,label) in ends.iter().zip([
            "When Rust matches Some, ".to_string(),
            format!("On return at L{exit}, when Rust matches None, ")
        ]) {
            assert_eq!(r["explain"],format!("{label}tp goes out of scope. Nothing is left to drop."));
            assert_eq!(r["brief"],format!("{label}tp leaves scope. Nothing dropped."));
        }
    }
}

#[test]
fn owner_permission_lists_are_complete_or_absent(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"c8_13_hashmap_moves_keys");
    for src in ["field_name","field_value"]{
        let first=rows.iter().find(|r|r["fact"]["kind"]=="Access" &&
            r["fact"]["place"]["name"]==src).unwrap();
        assert_eq!(first["next_call"][0],7);
        assert_eq!(first["next_call"][1],"insert");
        assert_eq!(first["explain"],format!("{src} owns its String here, until it moves into insert on L7."));
        assert!(first["brief"].as_str().unwrap().contains("move into insert on L7"));
    }
    let (_,rows)=render_source(d.path(),"legend",r#"fn f(x:String,c:bool){
    let a=String::new();
    if c {drop(x);}
    drop(a)
}"#,true);
    let rows=rows["records"].as_array().unwrap();
    for row in rows.iter().filter(|r|r["fact"]["kind"]=="Access" && r["fact"]["place"]["name"]=="x"){
        assert!(row["next_call"].is_null());
        assert!(!row["explain"].as_str().unwrap().contains("You can read"));
    }
}

#[test]
fn static_pointer_and_reborrow_identify_the_static(){
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render_source(d.path(),"static_owner",r#"struct Counter(u32);
static GLOBAL:Counter=Counter(9);
fn f(){
    let r:&'static Counter=&GLOBAL;
    let _=r.0;
}"#,true);
    let rows=rows["records"].as_array().unwrap();
    let p=rows.iter().find(|r|r["fact"]["kind"]=="Store" && r["fact"]["dest"]["name"]=="r").unwrap();
    assert_eq!(p["static_ref"][0],"GLOBAL");
    assert_eq!(p["explain"],"r now holds an immutable reference to the static GLOBAL.");
    assert!(p["brief"].as_str().unwrap().contains("the static GLOBAL"));
}

#[test]
fn macro_result_borrowed_outside_expansion_has_its_own_drop() {
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"borrow_through_aggregate_1340");
    for (line,callee) in [(146,"first_res"),(149,"head")] {
        assert!(rows.iter().any(|r|r["fact"]["kind"]=="Drop" && r["fact"]["temporary"]==true &&
            r["mark"].as_str().is_some_and(|s|s.starts_with("(temporary") && s.contains(&format!("@L{line}:dot:temporary_drop"))) &&
            r["explain"]==format!("{callee} borrows this temporary immutably until the call returns. Rust drops this temporary here.") &&
            r["brief"]==format!("{callee} borrows this temporary immutably for the call. This temporary dropped.")));
    }
}

#[test]
fn transfer_paths_do_not_qualify_type_properties() {
    let d=tempfile::tempdir().unwrap();
    let (_,rows)=render(d.path(),"arm_join_boundaries_1966");
    for copy in [false,true] {
        let r=rows.iter().find(|r|r["fact"]["kind"]=="CopyBehavior"
            && r["fact"]["copy"]==copy && !r["arm"].is_null()).unwrap();
        assert!(r["label"].is_null() && r["scope_anchor"].is_null());
        for style in ["explain","brief"] {
            let s=r[style].as_str().unwrap();
            assert!(s.contains("Copy") && !s.starts_with("When ") && !s.starts_with("In the "),"{s}");
        }
        assert!(rows.iter().any(|q|q["node"]==r["node"] && q["arm"]==r["arm"] &&
            q["cue"]==r["cue"] && q["fact"]["kind"]==r["fact"]["origin"]
            && !q["label"].is_null()));
    }
}

#[test]
fn the_hovered_side_keeps_the_permission_and_the_join_keeps_the_move(){
    check("c6_04_match_moves_string",&[
        ("opt@L4-5:branch_line:full_privilege/side1","In the None arm, opt owns its Option.","In the None arm, opt owns its Option."),
        ("opt@L4-5:branch_line:full_privilege_uninit/side2","can’t use opt as a whole","No whole use of opt."),
        ("opt@L6:dot:branch_join","In the Some arm, moving","In the Some arm, the String in opt moved out."),
    ],&[]);
    check("c8_03_vec_get_match",&[
        ("hdr:third₂","third₂ shadows third.","declared on line 5."),
    ],&[]);
}

#[test]
fn brackets_and_give_back_arrows_keep_distinct_borrows(){
    check("c4_06_nll_shared_then_mut",&[
        ("hdr:s","s, mutable","s, mutable"),
        ("r1@L3-5:bracket","You can read s through r1.","immutable reference to s."),
        ("r3@L6-8:bracket","You can read and change s through r3.","mutable reference to s."),
        ("r1>s@L5:arrow:static_die","created for r1 ends","created for r1 ends"),
        ("r2>s@L5:arrow:static_die","created for r2 ends","created for r2 ends"),
    ],&[]);
}

#[test]
fn a_mutable_bracket_spanning_another_loan_must_not_grant_access(){
    let dir=tempfile::tempdir().unwrap();
    let src=r#"fn main() {
    let mut s = String::new();
    let m = &mut s;
    let r = &mut *m;
    r.push('a');
    m.push('b');
}"#;
    let (svg,_)=render_source(dir.path(),"nested_bracket",src,true);
    let doc=Document::parse(&svg).unwrap();
    let mut seen=BTreeSet::new();
    for n in doc.descendants().filter(|n|n.attribute("data-rv-kind")==Some("bracket") &&
        n.attribute("data-rv-var")==Some("m")){
        let row=n.attribute("data-rv-line").unwrap().parse::<usize>().unwrap();
        assert_eq!(n.attribute("data-rv-line-end").unwrap().parse::<usize>().unwrap(),row+1);
        seen.insert(row);
        for attr in [replay::TEXT,replay::BRIEF]{
            let tip=n.attribute(attr).unwrap();
            assert!(tip.contains("mutable reference to s"),"{tip}");
            assert_eq!(tip.contains("can read"),row!=4,"after line {row} {tip}");
        }
        for edit in ["let _ = &*m;", "m.push('x');"]{
            let mut lines=src.lines().collect::<Vec<_>>();
            lines.insert(row,edit);
            let path=dir.path().join("inserted.rs");
            fs::write(&path,lines.join("\n")).unwrap();
            let check=Command::new("rustc").arg(&path).arg("--emit=metadata")
                .arg("--out-dir").arg(dir.path()).output().unwrap();
            assert_eq!(check.status.success(),row!=4,"{row} {edit} {}",String::from_utf8_lossy(&check.stderr));
            if row==4{
                let err=String::from_utf8_lossy(&check.stderr);
                assert!(err.contains("E0499") || err.contains("E0502"),"{err}");
            }
        }
    }
    assert_eq!(seen,BTreeSet::from([3,4,5]));
}

#[test]
fn enabling_the_census_cannot_add_or_remove_a_hover(){
    let dir=tempfile::tempdir().unwrap();
    for name in ["c4_06_nll_shared_then_mut","c6_04_match_moves_string","m_11_unreachable_arm"]{
        let normal=render_with_census(dir.path(),name,false);
        let census=render_with_census(dir.path(),name,true);
        let tips=|svg:&str|Document::parse(svg).unwrap().descendants()
            .filter_map(|n|Some((n.attribute("data-rv-id")?.to_owned(),
                n.attribute(replay::TEXT).map(str::to_owned),n.attribute(replay::BRIEF).map(str::to_owned))))
            .collect::<Vec<_>>();
        assert_eq!(tips(&normal.0),tips(&census.0),"{name}");
    }
}

// The first painted line is now independently hoverable. Verify the
// complete duplicate and its exact center before testing its premises.
fn assert_stroke_duplicate<'a>(rows:&'a [Value],side:&Value,part:&str)->&'a Value{
    let center=side["mark"].as_str().unwrap().strip_suffix(part).unwrap();
    let src=side["fact"]["label"]["Related"]["original"].as_u64().unwrap();
    let proof=&rows[src as usize];
    assert_eq!(proof["id"],src);
    assert_eq!(proof["mark"],center);
    assert_eq!(proof["fact"]["kind"],"Access");
    for key in ["body","witness","route","explain","brief"]{
        assert_eq!(proof[key],side[key],"{center} {key}");
    }
    proof
}

#[test]
fn no_ownership_across_a_move_in_a_one_row_guard() {
    for file in ["edition2024/chain_block_if_1287", "edition2024/if_let_chain_nested_effects"] {
        let dir=tempfile::tempdir().unwrap();
        let (_,rows)=render(dir.path(),file);
        assert!(rows.iter().any(|p|p["fact"]["kind"]=="Move" && p["fact"]["source"]["name"]=="s"));
        let mut covered=0;
        for q in &rows {
            let mark=q["mark"].as_str().unwrap();
            if mark.starts_with("s@") && mark.contains(":branch_line:full_privilege_uninit") {
                covered+=1;
                assert!(q["fact"]["label"].get("Holding").is_none(),"{file} {mark}");
                for k in ["brief","explain"] {
                    assert!(!q[k].as_str().unwrap().contains("owns its String"),"{file} {mark}");
                }
            }
        }
        assert!(covered>0,"{file}");
    }
}


#[test]
fn labelled_arrival_occurs_after_the_body() {
    let d=tempfile::tempdir().unwrap();
    let (_,audit)=render_source(d.path(),"labelled",r#"fn run(flag: bool, stop: bool) {
    let mut s = String::from("x");
    'blk: {
        if flag {
            drop(s);
        }
        if stop { break 'blk; }
        if flag {
            s = String::new();
        }
    }
}
"#,true);
    let ps=audit["records"].as_array().unwrap();
    let first=ps.iter().find(|q|q["fact"]["kind"]=="Access" &&
        q["mark"].as_str().unwrap().starts_with("s@L2-")).unwrap();
    assert_eq!(first["explain"],"s owns its String.");
    assert!(!ps.iter().any(|q|q["mark"].as_str().unwrap().starts_with("s@L2-") &&
        q["explain"].as_str().unwrap().contains("moved")));
}

#[test]
fn same_cleanup_has_distinct_variant_tests_on_two_returns() {
    let d=tempfile::tempdir().unwrap();
    let (_,audit)=render_source(d.path(),"two_returns",r#"fn run(v: Vec<String>, o: Option<String>, m: &String) -> Option<usize> {
    if let Some(x) = v.first() && m.len() > 2 {
        let Some(x2) = v.first() else { return None; };
    }
    let Some(x3) = o else { return None; };
    Some(x3.len())
}
"#,true);
    let ps=audit["records"].as_array().unwrap();
    let drop_at=|line:&str| ps.iter().find(|q|q["fact"]["kind"]=="Drop" &&
        q["mark"].as_str().unwrap().starts_with(line)).unwrap();
    let (early,late)=(drop_at("o@L3:"),drop_at("o@L5:"));
    assert_ne!(early["fact"]["exit"],late["fact"]["exit"]);
    for style in ["explain","brief"] {
        let words=early[style].as_str().unwrap();
        assert!(words.contains("For Some") && words.contains("flag") && words.split_whitespace().count()<=25);
        assert!(!words.contains("o is None"));
        assert!(late[style].as_str().unwrap().contains("o is None"));
    }
}

#[test]
fn partial_move_covers_both_let_else_outcomes_on_the_selected_leg() {
    let d=tempfile::tempdir().unwrap();
    let (_,audit)=render_source(d.path(),"let_else",r#"struct Pair { a:String, b:String }
fn maybe(s:String)->Option<String>{Some(s)}
fn run(s:&String, p:Pair){
    if s.is_empty() {
        println!("{} {}", p.a, s);
        let Some(x) = maybe(p.a) else {
            let c = || s.len();
            return;
        };
    } else if s.is_empty() {
        println!("{}",p.a);
    } else {
        drop(p)
    }
}
"#,true);
    let ps=audit["records"].as_array().unwrap();
    for prefix in ["p@L6-8:branch_line:","p@L9-10:branch_line:"] {
        let part=ps.iter().find(|q|q["fact"]["kind"]=="Access" &&
            q["mark"].as_str().unwrap().starts_with(prefix)).unwrap();
        assert!(part["explain"].as_str().unwrap().contains("can’t use p as a whole"));
        assert!(part["explain"].as_str().unwrap().contains("read p.b"));
        assert!(part["evidence"].as_str().unwrap().contains("let-else after"));
    }
    assert!(!ps.iter().any(|q|q["mark"].as_str().unwrap().starts_with("p@L11") &&
        q["explain"].as_str().unwrap().contains("p.a was moved")));
}

#[test]
fn two_phase_read_through_parameter_names_receiver_and_referent() {
    let d=tempfile::tempdir().unwrap();
    let (_,audit)=render_source(d.path(),"reborrow_receiver",
        "fn f(v: &mut Vec<usize>){ v.push(v.len()); }",true);
    let r=audit["records"].as_array().unwrap().iter().find(|p|p["fact"]["kind"]=="Reserve").unwrap();
    assert_eq!(r["explain"],"push reserves a mutable borrow of *v. Until the call starts, v.len() can read *v, but another mutable borrow is blocked.");
    assert_eq!(r["brief"],"push reserves a mutable borrow of *v. v.len() can still read *v.");
}

#[test]
fn both_moves_during_a_conditional_swap_have_consequences() {
    let d=tempfile::tempdir().unwrap();
    let (_,audit)=render_source(d.path(),"swap_after_test",r#"fn swap(mut s:String,mut t:String,x:String) {
    if x.len() > 1 {
        drop(x);
    } else if s.len() > 1 {
        (s,t)=(t,s);
    }
}
"#,true);
    let records=audit["records"].as_array().unwrap();
    for name in ["s","t"] {
        let moved=records.iter().find(|q|q["fact"]["kind"]=="Consumed" &&
            q["mark"].as_str().unwrap().starts_with(&format!("{name}@L5:dot:"))).unwrap();
        let text=moved["explain"].as_str().unwrap();
        assert!(text.contains(&format!("can’t use {name} until reassignment")));
        assert!(text.split_whitespace().count()<=25);
        assert!(moved["brief"].as_str().unwrap().contains("Unusable until reassigned"));
    }
}

fn attachment_example(name: &str) -> Value {
    let d=tempfile::tempdir().unwrap();
    let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/attachment-tests").join(format!("{name}.rs"));
    render_source(d.path(),name,&fs::read_to_string(path).unwrap(),true).1
}

#[test]
fn names_become_available_after_the_entire_initializer(){
    for (case,name,last) in [("a02_if_value_move","n",8),("a03_match_value_move","r",9),("a06_label_block_value","r",8)]{
        let result=attachment_example(case);
        let mut inside=false;
        let mut after=false;
        for r in result["records"].as_array().unwrap().iter().filter(|x|
            x["fact"]["kind"]=="Access" && x["fact"]["place"]["name"]==name){
            let line=r["mark"].as_str().unwrap().split("@L").nth(1).unwrap().split('-').next().unwrap().parse::<usize>().unwrap();
            if line<last {
                assert_eq!(r["fact"]["access"]["BeforeBinding"]["last"],last,"{r}");
                assert!(r["explain"].as_str().unwrap().contains("isn’t in scope"));
                assert!(r["brief"].as_str().unwrap().contains("isn’t in scope"));
                inside=true;
            }else{
                after|=r["explain"].as_str().unwrap().contains(if name=="r"{"owns"}else{"holds"});
            }
        }
        assert!(inside && after,"{case}");
    }
}

#[test]
fn early_break_does_not_join_the_fallthrough(){
    let a=attachment_example("r1_f1");
    let rows=a["records"].as_array().unwrap();
    let here=|p:&&Value|p["mark"].as_str().unwrap().starts_with("s@L4:dot:");
    assert!(rows.iter().filter(here).any(|p|p["explain"].as_str().unwrap().contains("ends")));
    assert!(!rows.iter().filter(here).any(|p|p["fact"]["kind"]=="Join"));
    assert!(rows.iter().any(|p|p["mark"].as_str().unwrap().starts_with("s@L6-")
        && p["explain"].as_str().unwrap().contains("moved")));
}

#[test]
fn parameter_header_distinguishes_mutable_reference_from_binding(){
    let a=attachment_example("x03_free_fn_mut_ref_field_compound");
    let header=a["records"].as_array().unwrap().iter().find(|r|
        r["mark"].as_str().unwrap().starts_with("hdr:c@") && r["fact"]["label"]["Column"]["arg"]==true).unwrap();
    assert_eq!(header["fact"]["label"]["Column"]["mutable"],false);
    assert_eq!(header["explain"],"c, a mutable reference parameter. You can’t reassign c.");
    assert_eq!(header["brief"],"c, a mutable reference parameter. No reassignment.");
}

#[test]
fn folded_exits_keep_their_own_binding_history(){
    for name in ["r2_f2","a08_question_mid"]{
        let a=attachment_example(name);
        let mut labels=std::collections::BTreeSet::new();
        for q in a["records"].as_array().unwrap().iter().filter(|q|q["fact"]["kind"]=="StorageEnd"
            && q["fact"]["place"]["name"]=="n"){
            let label=q["label"].as_str().unwrap();
            assert!(!label.is_empty());
            assert!(labels.insert(label));
            for key in ["explain","brief"] {
                assert!(q[key].as_str().unwrap().starts_with(label));
            }
            if q["fact"]["initialized"]==false {
                let expected=match name{
                    "r2_f2"=>"On the return at L4 or L6, ",
                    "a08_question_mid"=>"When ? returns early on L6, ",
                    _=>unreachable!(),
                };
                assert_eq!(label,expected);
                for key in ["explain","brief"]{
                    assert!(q[key].as_str().unwrap().contains("without initializing n"));
                }
            }
        }
        assert_eq!(labels.len(),2);
    }
}

#[test]
fn returning_inside_a_loop_is_not_a_break(){
    let a=attachment_example("r3_f3");
    let q=a["records"].as_array().unwrap().iter().find(|q|q["mark"].as_str().unwrap().starts_with("i@L6:dot:")
        && q["fact"]["kind"]=="StorageEnd").unwrap();
    for key in ["explain","brief"]{assert!(q[key].as_str().unwrap().starts_with("When i == 2, "));}
}

#[test]
fn each_branch_names_only_its_own_borrow(){
    let a=attachment_example("r4_f4");
    let mut seen=std::collections::BTreeSet::new();
    for q in a["records"].as_array().unwrap().iter().filter(|q|
        q["fact"]["access"]["Constraint"].is_object() && q["fact"]["place"]["name"]=="v"){
        let mark=q["mark"].as_str().unwrap();
        for key in ["explain","brief"]{
            let t=q[key].as_str().unwrap();
            for (start,line) in [("v@L4-5:","from L4"),("v@L5-6:","from L5")]{
                if mark.starts_with(start){assert!(t.contains(line),"{t}");seen.insert(start);}
            }
            if mark.starts_with("v@L6-7:"){assert!(!t.contains("from L"));seen.insert("joined");}
        }
    }
    assert_eq!(seen.len(),3);
}

#[test]
fn a_field_loan_distinguishes_siblings_from_the_whole(){
    let a=attachment_example("r5_m1");
    for root in ["o","o.inn"]{
        let q=a["records"].as_array().unwrap().iter().find(|q|
            q["fact"]["place"]["name"]==root && q["fact"]["access"]["Constraint"]["target"]["name"]=="o.inn.a").unwrap();
        for style in ["explain","brief"]{
            let t=q[style].as_str().unwrap();
            assert!(t.contains("change o.inn.a") && t.contains("borrow o.inn.a mutably") && !t.contains("change it"),"{t}");
        }
    }
}

#[test]
fn only_the_capture_is_accessible_inside_the_closure(){
    let a=attachment_example("c13_11_sort_by_key_fnmut");
    let mut seen=(0,0);
    for q in a["records"].as_array().unwrap().iter().filter(|q|q["fact"]["access"]=="ExclusiveLoan"){
        match q["fact"]["place"]["name"].as_str().unwrap(){
            "num_sort_operations"=>{
                seen.0+=1;
                assert_eq!(q["capture_loan"][1],"Mutable");
                assert_eq!(q["explain"],"The closure borrows num_sort_operations mutably.");
                assert_eq!(q["brief"],"Closure borrows num_sort_operations mutably.");
            }
            "list"=>{
                seen.1+=1;
                assert!(q["capture_loan"].is_null());
                assert!(q["brief"].as_str().unwrap().contains("No direct access"));
            }
            _=>()
        }
    }
    assert_eq!(seen,(2,1));
}

#[test]
fn a_later_move_does_not_hide_a_readable_sibling(){
    let a=attachment_example("r6_m3");
    let rows=a["records"].as_array().unwrap();
    let before=rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with("p@L4-5:line:")).unwrap();
    let fields=before["fact"]["readable_fields"].as_array().unwrap();
    assert_eq!(fields.iter().map(|f|f["name"].as_str().unwrap()).collect::<Vec<_>>(),["p.y","p.z"]);
    for style in ["explain","brief"]{
        assert!(before[style].as_str().unwrap().contains("p.y and p.z"));
        assert!(before[style].as_str().unwrap().contains("p.x"));
        assert!(!before[style].as_str().unwrap().contains("may"));
        assert!(!before[style].as_str().unwrap().contains("Possible"));
    }
    let after=rows.iter().find(|r|r["mark"].as_str().unwrap().starts_with("p@L6-")).unwrap();
    assert!(!after["explain"].as_str().unwrap().contains("read p.y"));
}

#[test]
fn both_element_moves_are_named_on_the_array(){
    let a=attachment_example("m5");
    let r=a["records"].as_array().unwrap().iter().find(|r|
        r["mark"].as_str().unwrap().starts_with("arr@L3-5:line:")).unwrap();
    let indices=r["moved_elements"].as_array().unwrap();
    assert_eq!(indices.len(),2);
    for (i,n) in indices.iter().enumerate(){
        assert_eq!(n["id"]["projection"][0]["constant_index"]["offset"],i);
    }
    for style in ["explain","brief"]{
        let t=r[style].as_str().unwrap();
        assert!(t.contains("arr[0] and arr[1]") && t.contains("whole"),"{t}");
    }
}

#[test]
fn both_possible_inputs_stay_borrowed_through_the_result() {
    // A runtime choice of input is not a static choice. Dropping
    // either String before the println gives E0505. Without the
    // print, either drop is accepted.
    for (file, owners) in [
        ("c10_06_longest", &["string1"][..]),
        ("c10_07_longest_inner_scope", &["string1", "string2"][..]),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (_, rows) = render(d.path(), file);
        for owner in owners {
            let r = rows.iter().find(|x| {
                x["fact"]["access"]=="SharedLoan" && x["fact"]["place"]["name"]==*owner
            }).unwrap();
            assert_eq!(r["carriers"][0][0]["name"], "result");
            assert!(r["carriers"][0][1].is_number());
            assert!(r["explain"].as_str().unwrap().contains(
                &format!("The signature keeps {owner} immutably borrowed for result.")));
            assert!(r["brief"].as_str().unwrap().contains(
                &format!("result keeps {owner} immutably borrowed.")));
            for style in ["explain","brief"] {
                assert!(!r[style].as_str().unwrap().contains("through result"));
            }
        }
    }
}

#[test]
fn simultaneous_holders_have_different_loan_indices() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "c4_08_string_slices");
    let r = rows.iter().find(|x| x["mark"].as_str().unwrap().starts_with("s@L4-5:line:")).unwrap();
    let carriers = r["carriers"].as_array().unwrap();
    assert_eq!(carriers.len(), 2);
    assert_ne!(carriers[0][1], carriers[1][1]);
    for style in ["explain", "brief"] {
        assert!(r[style].as_str().unwrap().contains("through hello and world"));
    }
}

#[test]
fn indexing_uses_the_written_expression_and_preserves_extra_dereferences() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "c4_09_first_word_str");
    let caption = rows.iter().find(|r| r["mark"] == "i>index@L5:fn:copy").unwrap();
    for style in ["explain", "brief"] {
        assert_eq!(caption[style], "s[0..i]");
    }
    let (_, rows) = render(d.path(), "borrow_elem_vec_of_refs_894");
    let copy = rows.iter().find(|r| r["mark"] == "i>index@L12:arrow:copy").unwrap();
    assert_eq!(copy["written"]["Index"], "names[i]");
    assert_eq!(copy["explain"], "names[i] uses a copy of i.");
    assert_eq!(copy["brief"], "Copy of i for names[i].");
    let (_, rows) = render(d.path(), "approx_element_ref_689");
    let portions: Vec<_> = rows.iter().filter(|r|
        r["mark"]=="n@L10:dot:acquire" && r["operator_place"]=="*slots[0]").collect();
    assert_eq!(portions.len(), 3);
    for r in portions {
        for style in ["explain", "brief"] {
            assert!(r[style].as_str().unwrap().contains("*slots[0]"));
        }
    }
}

#[test]
fn projected_fields_wait_for_the_root_binding() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "p4_note_review");
    let fields: Vec<_> = rows.iter().filter(|r|
        r["mark"].as_str().unwrap().starts_with("r@b28_p0.0@L86-87:branch_line:")).collect();
    // Both originals and all six physical sides and bevels must
    // describe the waiting interval before either value is bound.
    assert_eq!(fields.len(), 8);
    let (labels,fields):(Vec<_>,Vec<_>)=fields.into_iter().partition(|r|r["fact"]["kind"]=="Caption");
    assert_eq!(labels.len(),6);
    for r in labels {
        assert_eq!(r["explain"],"r isn’t in scope until its let ends.");
        assert_eq!(r["brief"],"r isn’t in scope until its let ends.");
    }
    assert_eq!(fields.len(),2);
    for r in fields {
        let pending = &r["fact"]["access"]["BeforeBinding"];
        assert_eq!(pending["binding"], "r");
        assert_eq!(pending["last"], 87);
        assert_eq!(r["explain"], "r isn’t in scope until its let ends.");
        assert_eq!(r["brief"], "r isn’t in scope yet.");
    }
}

#[test]
fn written_method_survives_line_break_and_slice_conversion() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "clos1_map_closure");
    let borrow = rows.iter().find(|x| x["explain"] == "iter borrows v immutably.").unwrap();
    let relay = rows.iter().find(|x| x["fact"]["receiver"]=="iter" &&
        x["fact"]["mode"]["Lent"]["deref"]==true).unwrap();
    assert_eq!(borrow["written"]["Method"]["method"], "iter");
    assert_eq!(relay["written"]["Method"]["receiver"], "v");
    assert_eq!(relay["fact"]["callee"], "deref");
    assert_eq!(relay["adjustment"]["slice_owner"]["id"], borrow["fact"]["loan"]["source"]["id"]);
    assert_eq!(relay["explain"], "iter reborrows the slice from v immutably.");
    assert_eq!(relay["brief"], "Immutable reborrow of the slice from v for iter.");

    let (_, rows) = render(d.path(), "shapes/v13_s15_deref_coercion_slice_mut");
    let relay = rows.iter().find(|x| x["fact"]["receiver"]=="double" &&
        x["fact"]["mode"]["Lent"]["deref"]==true).unwrap();
    assert_eq!(relay["fact"]["callee"], "deref_mut");
    assert_eq!(relay["adjustment"]["standard"], true);
    assert_eq!(relay["adjustment"]["slice_owner"]["name"], "v");
    assert_eq!(relay["explain"], "xs in double receives a mutable reborrow of the slice from v.");
    assert_eq!(relay["brief"], "Mutable reborrow of the slice from v for xs in double.");
}

#[test]
fn overloaded_index_retains_the_projected_element_and_result() {
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "arm_local_lender_outer_holder_1498");
    for (to,name) in [("x1","v[..][0]"), ("rest","v[..][1..]")] {
        let f = rows.iter().find(|r| r["fact"]["kind"]=="Result" &&
            r["fact"]["dest"]["name"]==to && r["fact"]["via"]["Portion"]["mode"]=="Borrow").unwrap();
        assert_eq!(f["operator_place"], name);
        assert_eq!(f["route"][1], "bb6[2]");
        for style in ["explain","brief"] {
            assert!(f[style].as_str().unwrap().contains(name));
        }
    }
    let (_, rows) = render(d.path(), "element_box_field_borrow_1176");
    let f = rows.iter().find(|r| r["operator_place"]=="people[0].age").unwrap();
    assert_eq!(f["fact"]["callee"], "index_mut");
    assert_eq!(f["explain"], "This stores a mutable reference to people[0].age in age.");
    let (_, rows) = render(d.path(), "borrow_through_aggregate_1340");
    let f = rows.iter().find(|r| r["fact"]["via"]=="Scratch" &&
        r["written"]["Index"]=="o[1..]").unwrap();
    assert_eq!(f["explain"], "Rust uses a temporary immutable reference to access o[1..].");
    assert_eq!(f["brief"], "Temporary immutable reference for o[1..].");
}

#[test]
fn a_while_let_failure_is_a_loop_exit() {
    // The HIR While header has a Some(x) pattern. The failing
    // discriminant goes to bb14, distinct from the break in bb11.
    let a = attachment_example("a09_while_borrow");
    let rows = a["records"].as_array().unwrap();
    let failure = rows.iter().find(|r| r["witness"] == "Edge(bb7[3], bb14[0])"
        && r["fact"]["kind"] == "End").unwrap();
    assert_eq!(failure["cue"]["Enum"]["choice"]["Variant"], "None");
    assert_eq!(failure["arm"], "bb7[3] -> bb14[0]");
    for style in ["explain", "brief"] {
        let text = failure[style].as_str().unwrap();
        assert!(text.starts_with("After the loop") && text.contains("None"), "{text}");
        assert!(!text.contains("arm") && text.contains("immutable borrow of v ends"), "{text}");
    }
    let pass = rows.iter().find(|r| r["witness"] == "Edge(bb9[3], bb9[4])"
        && r["fact"]["kind"] == "End").unwrap();
    assert_eq!(pass["label"], "On each pass, ");
}

#[test]
fn conditional_field_move_is_still_conditional() {
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render_source(dir.path(), "conditional",
        "struct P { x: String, y: String }
fn f(p: P, take: bool) {
    if take { drop(p.x); }
    let _n = p.y.len();
    drop(p.y);
}", false);
    let rows = a["records"].as_array().unwrap();
    let r = rows.iter().find(|q| q["mark"].as_str().unwrap().starts_with("p@L3-4:line:")
        && q["fact"]["kind"] == "Access").unwrap();
    assert!(r["fact"]["access"]["PartMoved"].is_object(), "{r}");
    assert!(r["explain"].as_str().unwrap().contains("may have"));
    assert!(r["brief"].as_str().unwrap().contains("Possible"));
}

#[test]
fn an_incoming_lane_keeps_its_value_before_the_shared_merge() {
    // Both gotos from the 0 arm leave v initialized. bb17[1]
    // (the other arm) is the only arrival after a whole move.
    for (name, prefix, edges) in [
        ("n1_lane","v@L9-10:branch_line",["bb9[4], bb18[0]", "bb12[5], bb18[0]"]),
        ("n1_loop","v@L11-12:branch_line",["bb10[4], bb14[0]", "bb11[5], bb14[0]"]),
    ] {
        let audit = attachment_example(name);
        let records = audit["records"].as_array().unwrap();
        let mut seen = false;
        for r in records.iter().filter(|r| r["mark"].as_str().unwrap().starts_with(prefix)) {
            let text=r["explain"].as_str().unwrap();
            assert!(!text.contains("can’t read"), "{r}");
            if text.contains("before the paths rejoin") {
                assert!(text.contains("v still owns its Vec"));
                assert!(r["brief"].as_str().unwrap().contains("owns its Vec"));
                assert!(edges.iter().all(|edge|r["witness"].as_str().unwrap().contains(edge)));
                seen=true;
            }
        }
        assert!(seen, "{name}");
        assert!(records.iter().any(|r|r["mark"].as_str().unwrap().starts_with("v@L") &&
            r["mark"].as_str().unwrap().contains(":line:") &&
            r["explain"].as_str().unwrap().contains("may have been moved out")));
    }
}

#[test]
fn an_imaginary_move_blocks_a_read_after_the_join() {
    // The compiler accepts &s2 in the else arm before L35.
    // The same insertion after L36 gives E0382. bb6[1] has
    // only an imaginary entry from the irrefutable pattern.
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "edition2024/dead_else_987");
    let row=rows.iter().find(|r|r["mark"]=="s2@L34-36:line:full_privilege").unwrap();
    assert_eq!(row["explain"], "Rust counts the move of s2 on L35 even though that line never runs. After the branches meet, you can’t read s2.");
    assert_eq!(row["brief"], "The move of s2 on L35 never runs but counts. After the branches meet, you can’t read s2.");
    assert!(row["evidence"].as_str().unwrap().contains("bb6[1]"));
}

#[test]
fn the_outer_join_does_not_deny_access_inside_its_else_arm() {
    // Reading s after L14 (still inside else) succeeds. The same
    // read after L15 fails with E0382 from the move into _w.
    let audit=attachment_example("inner_join");
    let rows=audit["records"].as_array().unwrap();
    assert!(!rows.iter().any(|r|r["mark"]=="s@L14:dot:branch_join" && r["fact"]["kind"]=="Join"));
    assert!(rows.iter().any(|r|r["mark"]=="s@L15:dot:branch_join" && r["fact"]["kind"]=="Join"
        && r["explain"].as_str().unwrap().contains("can’t read")));
}

#[test]
fn after_the_loop_points_beyond_the_actual_break() {
    let audit=attachment_example("loop_witness");
    let r=audit["records"].as_array().unwrap().iter()
        .find(|r|r["mark"]=="s@L11-12:branch_line:full_privilege").unwrap();
    for style in ["explain","brief"] {
        assert!(r[style].as_str().unwrap().starts_with("After the loop, "));
    }
    // bb6 precedes the vector creation. bb14[2] follows the
    // drop at the break and starts evaluation of println!.
    assert_eq!(r["cue"]["LoopExit"]["operation"],"bb14[2]");
}

#[test]
fn the_component_end_has_its_own_subject() {
    for (case,field,owner,line) in [("n4_column","p.n","p",6),("n3_nested","o.i","o",9)] {
        let audit=attachment_example(case);
        let rows=audit["records"].as_array().unwrap();
        let end=|name:&str|rows.iter().find(|r|r["mark"]==format!("{name}@L{line}:dot:owner_go_out_of_scope")).unwrap();
        let f=end(field);
        assert_eq!(f["explain"],format!("{field} goes out of scope with {owner}."));
        assert_eq!(f["brief"],format!("{field} leaves scope with {owner}."));
        // Follow the component to the exact drop proof, even when
        // the scope sentence now comes first on its parent's dot.
        let origin=f["fact"]["label"]["Related"]["original"].as_u64().unwrap() as usize;
        let drop=&rows[origin];
        assert_eq!(drop["node"],end(owner)["node"]);
        assert_eq!(drop["fact"]["kind"],"Drop");
        assert_eq!(drop["witness"],f["witness"]);
        let (long, short) = if case == "n4_column" {
            ("p.b was moved out, so only p.a is dropped.", "p.a dropped (p.b moved out).")
        } else {
            ("Rust drops o.z. o.i.x and o.i.y were moved out.", "Rust drops o.z. o.i.x and o.i.y were moved out.")
        };
        assert_eq!(drop["explain"],long);
        assert_eq!(drop["brief"],short);
    }
}

#[test]
fn the_let_completes_after_the_branch_value_is_computed() {
    for (case, mark, value) in [
        ("a02_if_value_move","n@L5:dot:staged_init","usize"),
        ("n6_shadow","s₂@L5:dot:staged_init","String moved from s"),
        ("n6_shadow","String::new>s₂@L7:arrow:move","String::new"),
        ("n6_shadow","s₂@L7:dot:staged_init","String"),
    ] {
        let a=attachment_example(case);
        let row=a["records"].as_array().unwrap().iter().find(|r|
             r["mark"].as_str().unwrap().starts_with(mark) && matches!(r["fact"]["kind"].as_str(),Some("Store"|"Result"))).unwrap();
        for style in ["explain","brief"] {
            let s=row[style].as_str().unwrap();
            assert!(s.contains("let ends") && s.contains(value) && !s.contains(" now "), "{s}");
        }
    }
}

#[test]
fn a_live_immutable_reference_does_not_give_mutable_access() {
    // mm: &&mut String. Inserting mm.push('x') yields E0596.
    let a=attachment_example("n7_holder");
    let row=a["records"].as_array().unwrap().iter()
        .find(|r|r["mark"]=="s@L4-5:line:revoked_privilege").unwrap();
    for style in ["explain","brief"] {
        let s=row[style].as_str().unwrap();
        assert!(s.contains("immutable reference mm") && (s.contains("the mutable borrow of s") || s.contains("s mutably borrowed")) && !s.contains("through mm"), "{s}");
    }
    let a=attachment_example("n7_slice");
    let at=|mark:&str|a["records"].as_array().unwrap().iter().find(|r|r["mark"]==mark).unwrap();
    for style in ["explain","brief"] {
        assert!(at("arr@L2-3:line:revoked_privilege")[style].as_str().unwrap().contains("through x and y"));
        assert!(at("arr@L3-4:line:revoked_privilege")[style].as_str().unwrap().contains("through y"));
    }
}

#[test]
fn simultaneous_pattern_moves_keep_both_fields() {
    let a=attachment_example("n2_fields");
    let rows=a["records"].as_array().unwrap();
    // bb7[1] moves .0, bb7[3] moves .1. bb15 also admits
    // bb12 -> bb15 where neither payload field moved.
    for (mark,maybe) in [
        ("o@L3-5:branch_line:full_privilege_uninit",false),
        ("o@L5-6:line:full_privilege_uninit",true)
    ] {
        let r=rows.iter().find(|x|x["mark"]==mark).unwrap();
        for style in ["explain","brief"] {
            let text=r[style].as_str().unwrap();
            assert!(text.contains("first and second fields of the Some part of o"),"{text}");
            assert!(text.contains("whole"),"{text}");
            assert_eq!(text.contains("may"),maybe,"{text}");
        }
        let ids=r["moved_elements"].as_array().unwrap();
        assert_eq!(ids.len(),2);
        for (i,n) in ids.iter().enumerate(){
            assert_eq!(n["id"]["projection"][0]["downcast"],1);
            assert_eq!(n["id"]["projection"][1]["field"],0);
            assert_eq!(n["id"]["projection"][2]["field"],i);
        }
    }
}

#[test]
fn nested_and_direct_siblings_have_distinct_readable_intervals() {
    let a=attachment_example("n3_nested");
    let rows=a["records"].as_array().unwrap();
    // Reading o.i.x after L5 gives E0382. o.i.y can be read
    // through L6 and then moves at bb10[7]. o.z stays initialized.
    for (mark,still,owner) in [
        ("o@L5-6:line",true,true), ("o@L6-7:line",true,true),
        ("o.i@L5-7:line",true,false), ("o@L7-9:line",false,true),
        ("o.i@L7-9:line",false,false), ("o@L9:dot:owner_go_out",false,true),
    ]{
        let r=rows.iter().find(|x|x["mark"].as_str().unwrap().starts_with(mark)).unwrap();
        for style in ["explain","brief"] {
            let s=r[style].as_str().unwrap();
            assert!(!s.contains("may") && !s.contains("Possible"),"{s}");
            assert!(s.contains("o.i.x") && s.contains("o.i.y"),"{s}");
            assert_eq!(s.contains("o.z"),owner,"{s}");
            assert_eq!(s.contains("o.i.x and o.i.y"),!still,"{s}");
            if still{assert!(s.contains("still"),"{s}")}
            if mark.contains(":dot:"){assert!(s.contains("drops o.z"),"{s}")}
        }
    }
}

#[test]
fn the_payload_move_is_certain_only_before_merging() {
    let d=tempfile::tempdir().unwrap();
    for (case,lane,join,payload) in [
        ("c6_04_match_moves_string","opt@L4-5:branch_line:","opt@L6-7:line:","String in opt"),
        ("c9_01_result_match","r@L5-6:branch_line:","r@L6-7:line:","Err part of r")
    ]{
        let (_,rows)=render(d.path(),case);
        for (mark,maybe) in [(lane,false),(join,true)]{
            let hits=rows.iter().filter(|x|x["mark"].as_str().unwrap().starts_with(mark) &&
                x["fact"]["kind"]=="Access").collect::<Vec<_>>();
            assert!(!hits.is_empty());
            for r in hits{
                for style in ["explain","brief"]{
                    let s=r[style].as_str().unwrap();
                    assert!(s.contains(payload) && s.contains("whole"),"{s}");
                    assert_eq!(s.contains("may have") || s.contains("Possible"),maybe,"{s}");
                    if !maybe{assert!(s.contains("moved out"),"{s}")}
                }
            }
        }
    }
}

#[test]
fn a_local_retires_at_the_return_that_ends_its_path() {
    let a=attachment_example("n5_row");
    let ends=a["records"].as_array().unwrap().iter().filter(|r|r["fact"]["kind"]=="StorageEnd" &&
        r["fact"]["place"]["name"]=="i").collect::<Vec<_>>();
    assert_eq!(ends.len(),2);
    // bb4[1] returns s on L4. The other write to _0 is on L7.
    for (at,line,condition) in [("bb4[6]",4,"i == 2"),("bb7[7]",8,"(i < 10) is false")]{
        let r=ends.iter().find(|r|r["witness"]==format!("Point(At({at}))")).unwrap();
        assert!(r["mark"].as_str().unwrap().starts_with(&format!("i@L{line}:dot:")));
        for style in ["explain","brief"]{
            let s=r[style].as_str().unwrap();
            assert!(s.contains(condition) && s.contains("scope"),"{s}");
        }
    }
    let a=attachment_example("n5_exits");
    let rows=a["records"].as_array().unwrap();
    // Both writes of () at bb1[1] and bb4[1] reach bb8[2].
    // The declaration on L8 executed. The write to n did not.
    let end=rows.iter().find(|r|r["fact"]["kind"]=="StorageEnd" &&
        r["witness"]=="Point(At(bb8[2]))").unwrap();
    for style in ["explain","brief"]{
        let s=end[style].as_str().unwrap();
        assert!(s.contains("L10 or L14") && s.contains("without initializing n") &&
            !s.contains("skipped the binding"),"{s}");
    }
}

#[test]
fn a_failed_question_retires_the_binding_on_the_question_row() {
    let dir=tempfile::tempdir().unwrap();
    for (case,name,line) in [("c9_04_question_option","x",2),
        ("c9_07_question_result_string","n",2),("n5_exits","y₂",3)] {
        let a=if case=="n5_exits"{attachment_example(case)}else{render_with_census(dir.path(),case,true).1};
        let rows=a["records"].as_array().unwrap();
        let r=rows.iter().find(|x|x["fact"]["kind"]=="StorageEnd" &&
            x["fact"]["initialized"]==false && x["fact"]["place"]["name"]==name).unwrap();
        assert!(r["mark"].as_str().unwrap().starts_with(&format!("{name}@L{line}:dot:")));
        for style in ["explain","brief"]{
            let s=r[style].as_str().unwrap();
            assert!(s.contains('?') && s.contains(&format!("without initializing {name}")),"{s}");
        }
    }
}

#[test]
fn a_real_field_move_and_a_checked_whole_move_are_not_alternatives() {
    // c controls the field move on the only executable arm.
    // At the merge after L127 even &partial.1 is rejected, but
    // &partial is legal inside the dead else before L126.
    let d = tempfile::tempdir().unwrap();
    let (_, rows) = render(d.path(), "edition2024/dead_else_review_1873");
    for col in ["partial", "partial.0"] {
        let mark = format!("{col}@L125-127:line:");
        let mut n = 0;
        for r in rows.iter().filter(|r|r["mark"].as_str().unwrap().starts_with(&mark)) {
            n += 1;
            let text = r["explain"].as_str().unwrap();
            let brief = r["brief"].as_str().unwrap();
            assert_eq!(text, format!("Rust counts L126’s move of partial though it never runs. partial.0 can move on L123. After the branches meet, you can’t read {col}."));
            assert_eq!(brief, format!("L126’s move of partial never runs but counts. partial.0 may move on L123. No read of {col} after the branches meet."));
            for at in ["bb6[3]", "bb2[2]", "bb8[0]"] {
                assert!(r["evidence"].as_str().unwrap().contains(at));
            }
        }
        assert!(n > 0);
    }
}

#[test]
fn a_future_refill_is_not_a_possible_move_before_the_test() {
    check("edition2024/assignment_review_p4",
        &[("pair@L55-56:line:", "pair.left was moved out.", "pair.left moved out.")],
        &[]);
}

#[test]
fn a_drop_on_a_return_names_the_earlier_row() {
    // One path writes None on L17. Pair has been destructured
    // before either exit. Nothing remains to drop on either.
    check("edition2024/progen_1906_1127_08_oracle_usable", &[(
        "p@L22:dot:owner_go_out_of_scope",
        "On return at L17, when s.len() &gt; 1 and flag is true, p goes out of scope. Nothing is left to drop.",
        "On return at L17, when s.len() &gt; 1 and flag is true, p leaves scope. Nothing dropped."
    )], &[]);
}

#[test]
fn a_receipt_inside_a_destructuring_let_waits_for_the_binding() {
    // The same binding receives u1 or u2, never both.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "branch_destructure_lenders_1405");
    let doc = Document::parse(&svg).unwrap();
    let node = doc.descendants().find(|e| e.attribute("data-rv-id")
        .is_some_and(|id| id.starts_with("x@L22:dot:delivery"))).unwrap();
    let text = node.attribute(replay::TEXT).unwrap();
    let brief = node.attribute(replay::BRIEF).unwrap();
    for source in ["u1", "u2"] {
        assert!(text.contains(&format!("x receives an immutable reference to {source} once the let ends on L25")), "{text}");
        assert!(brief.contains(&format!("x gets an immutable reference to {source} at binding (L25)")), "{brief}");
    }
}

#[test]
fn the_guard_freezes_the_scrutinee_then_copies_only_if_selected() {
    // ForGuard, Eq/Lt switch and the true leg's Copy are distinct.
    let copy = "If it succeeds, x gets a copy of n.";
    let arm = "msg isn’t in scope until its let ends.";
    check("c6_10_match_guard", &[
        ("n@L4:dot:", "You can’t reassign n during the guard.", "prevents reassigning n."),
        ("n@L4:dot:", copy, copy),
        ("msg@L4-5:branch_line:", arm, arm),
    ], &[]);
}

#[test]
fn the_returning_operator_names_the_written_comparison() {
    let explain = "ends when the comparison item &gt; largest finishes.";
    let brief = "ends after the comparison item &gt; largest.";
    check("c10_01_largest_generic", &[
        ("item@L4:dot:", explain, brief),
        ("largest@L4:dot:", explain, brief),
    ], &[]);
}

#[test]
fn an_empty_parameter_has_one_scope_end_and_keeps_the_explanation() {
    check("c5_07_method_self_consume", &[(
        "self@L8:dot:",
        "Parameter self goes out of scope when the function returns. Nothing is left to drop.",
        "self goes out of scope on return. Nothing dropped.",
    )], &["returns. self goes out of scope."]);
}

#[test]
fn both_branches_finish_the_direct_uses() {
    for name in ["x", "y"] {
        check("c10_07_longest_inner_scope", &[(
            &format!("{name}@L2:dot:"),
            &format!("won’t use {name} directly after either branch."),
            &format!("Last direct use of {name} on both paths."),
        )], &[]);
    }
}

#[test]
fn a_single_named_input_keeps_the_reference_and_its_recipient() {
    check("c4_07_first_word_loop", &[(
        "s@b4_p1@L13:call:",
        "Rust borrows s immutably, then reborrows it for s in first_word.",
        "Immutable borrow of s, then reborrow for s in first_word.",
    )], &[]);
}

#[test]
fn a_noncopy_receiver_moves_into_the_method() {
    check("c8_14_hashmap_entry", &[(
        "map@L7:call:",
        "On each pass, or_insert takes ownership of entry’s result for map.",
        "On each pass, move from entry’s result for map to or_insert.",
    )], &[]);
}

#[test]
fn an_initializer_component_waits_for_the_whole_value() {
    // rect1's pattern and initializer make a single let on L9–12.
    check("c5_12_dbg_macro", &[(
        "rect1@L9:dot:delivery",
        "rect1.height receives a constant once the let ends on L12.",
        "rect1.height gets a constant at binding (L12)."
    )], &[]);
}

#[test]
fn arm_lines_draw_the_state_before_merging() {
    for (case, leg, start, count) in [
        ("n1_lane", "25.0", "9", 3),
        ("n1_lane", "25.0", "13", 6),
        ("n1_loop", "26.0", "11", 6),
    ] {
        let d = tempfile::tempdir().unwrap();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../scripts/attachment-tests").join(format!("{case}.rs"));
        let (svg, _) = render_source(d.path(), case, &fs::read_to_string(path).unwrap(), true);
        // Hover areas, both visible sides and each half of the slant.
        let doc = Document::parse(&svg).unwrap();
        let lines: Vec<_> = doc.descendants().filter(|n|
            n.attribute("data-rv-var") == Some("v") &&
            n.attribute("data-rv-leg") == Some(leg) &&
            n.attribute("data-rv-line") == Some(start) &&
            n.attribute("data-rv-kind") == Some("branch_line") &&
            matches!(n.tag_name().name(), "line" | "polygon")).collect();
        assert_eq!(lines.len(), count, "{case} L{start}");
        for n in lines {
            assert_eq!(n.attribute("data-rv-state"), Some("full_privilege"), "{case} L{start}");
            assert!(n.attribute("data-rv-id").unwrap().contains(":full_privilege"));
            if n.tag_name().name() == "line" {
                assert!(n.attribute("style").unwrap().contains("stroke-dasharray: none"));
            }
            for style in [replay::TEXT, replay::BRIEF] {
                assert!(n.attribute(style).unwrap().contains("owns its Vec"));
            }
        }
    }
}

#[test]
fn one_pattern_has_one_sentence_on_both_dots() {
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(d.path(), "n2_pair", include_str!("../../scripts/attachment-tests/n2_fields.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    let rows = side["records"].as_array().unwrap();
    for mark in ["o@L3:dot:move", "o@L5:dot:branch_join"] {
        let target = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(mark)).unwrap();
        for style in [replay::TEXT, replay::BRIEF] {
            assert_eq!(target.attribute(style), Some("In the Some arm, both fields of o’s Some part move out, so you can’t use o as a whole."));
        }
        let parts: Vec<_> = rows.iter().filter(|r| r["mark"] == mark).collect();
        assert_eq!(parts.len(), 2);
        for (i, at) in ["Point(At(bb7[1]))", "Point(At(bb7[3]))"].iter().enumerate() {
            let r = parts[i];
            assert_eq!(r["witness"], *at);
            let q = r["fact"]["label"]["Related"]["original"].as_u64()
                .map_or(r, |id| &rows[id as usize]);
            assert_eq!(q["fact"]["kind"], "PartTaken");
            assert!(q["fact"]["some_pair"].is_array());
            assert_eq!(q["fact"]["part"]["id"]["projection"][2]["field"], i);
        }
    }
}

#[test]
fn a_remaining_field_prevents_a_pair_claim() {
    let d = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(d.path(), "n2_triple", r#"fn run(o: Option<(String, String, String)>) {
    if let Some((a, b, _)) = o {
        drop((a, b));
    }
}"#, true);
    assert!(!svg.contains("both fields"));
    let parts: Vec<_> = log["records"].as_array().unwrap().iter().filter(|r| r["fact"]["kind"] == "PartTaken").collect();
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().all(|r| r["fact"]["some_pair"].is_null()));
}

#[test]
fn both_split_results_stay_on_the_successful_iteration() {
    let d = tempfile::tempdir().unwrap();
    let (svg, rows) = render(d.path(), "n30_let_else_continue");
    let doc = Document::parse(&svg).unwrap();
    for (dest, slot, role) in [("key", "first", "delivery"), ("_value", "second", "last_use")] {
        let id = format!("{dest}@L6:dot:{role}");
        let mark = doc.descendants().find(|n| n.attribute("data-rv-id").is_some_and(|s| s.starts_with(&id))).unwrap();
        for (style, verb) in [(replay::TEXT, "receives"), (replay::BRIEF, "gets")] {
            let text = mark.attribute(style).unwrap();
            let receipt = format!("{dest} {verb} the {slot} field of the Some part of the result of split_once at binding (L9).");
            assert!(text.starts_with("On each pass where matching Some, ") && text.contains(&receipt), "{text}");
        }
        let proofs: Vec<_> = rows.iter().filter(|r| r["mark"] == mark.attribute("data-rv-id").unwrap()
            && r["fact"]["kind"] == "Handoff").collect();
        assert_eq!(proofs.len(), 1, "{dest}");
        assert_eq!(proofs[0]["fact"]["delivery"]["destination"]["Binding"]["dest"]["name"], dest);
    }
}

#[test]
fn a_long_projected_receipt_keeps_its_time_and_referent() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "ctor_cond_ref_value_1472");
    let doc = Document::parse(&svg).unwrap();
    let mark = doc.descendants().find(|n| n.attribute("data-rv-id")
        .is_some_and(|s| s.starts_with("ym@L37:dot:delivery"))).unwrap();
    for (style, verb) in [(replay::TEXT, "receives"), (replay::BRIEF, "gets")] {
        let text = mark.attribute(style).unwrap();
        assert_eq!(text.matches("L46").count(), 2, "{text}");
        assert!(text.contains(&format!("In the 2 arm, the Some payload of ym {verb} a copy of rm ")), "{text}");
        assert!(text.contains(&format!("For values other than 2, the Some payload of ym {verb} an immutable reference to what the copy of rm points to at binding (L46).")), "{text}");
    }
}

#[test]
fn a_long_condition_keeps_the_store_and_its_binding_line() {
    check("field_arms_lenders_siblings_1402", &[(
        "e@L30:dot:staged_init",
        "When (n == 0) is false and n == 1, e holds a struct of type One with 1 field at binding (L33).",
        "When (n == 0) is false and n == 1, e holds a struct of type One (1 field) once the let ends on L33.",
    )], &[]);
}

#[test]
fn source_dot_names_the_tuple_destination() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "field_move", include_str!("../../scripts/attachment-tests/b07.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some("a@L3:dot:move")).unwrap();
    for (style, limit) in [(replay::TEXT, 13), (replay::BRIEF, 8)] {
        let text = dot.attribute(style).unwrap();
        assert!(text.contains("to pair.0.") && text.contains("Copy") && text.split_whitespace().count() <= limit, "{text}");
        assert!(text.contains("can’t use a") || text.contains("Unusable."));
    }
}

#[test]
fn source_dot_names_the_addition() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "add_move", include_str!("../../scripts/attachment-tests/b05.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some("t@L10:dot:move")).unwrap();
    for (style, limit) in [(replay::TEXT, 18), (replay::BRIEF, 13)] {
        let text = dot.attribute(style).unwrap();
        assert!(text.starts_with("When i &lt; 3 and i != 1, t move") && text.contains("into +.") && text.split_whitespace().count() <= limit, "{text}");
        assert!(text.contains("can’t use t") || text.contains("Unusable."));
    }
    let (other, _) = render_source(d.path(), "named_add", r#"struct Sum(String);
impl Sum { fn add(self) -> String { self.0 } }
fn main() {
    let s = Sum(String::new());
    let t = s.add();
    drop(t);
}"#, true);
    let doc = Document::parse(&other).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id").is_some_and(|s| s.starts_with("s@L5:dot:move"))).unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        assert!(!dot.attribute(style).unwrap().contains('+'));
    }
}

#[test]
fn both_result_moves_share_one_consequence() {
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(d.path(), "both_results", include_str!("../../scripts/attachment-tests/b08.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    let id = "s@L2:dot:move";
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap();
    for style in [replay::TEXT, replay::BRIEF] {
        assert_eq!(dot.attribute(style).unwrap(),
            "s moves into t as Ok(s) when go is true, and as Err(s) otherwise. You can’t use s after either move.");
    }
    let lines: Vec<_> = side["records"].as_array().unwrap().iter().filter(|r| r["mark"] == id).collect();
    assert_eq!(lines.len(), 4);
    for i in 0..2 {
        assert_eq!(lines[i]["witness"], lines[i+2]["witness"]);
        assert_eq!(lines[i]["arm"], lines[i+2]["arm"]);
        assert_eq!(lines[i]["cue"]["Boolean"]["value"], i == 0);
    }
    let (other, _) = render_source(d.path(), "one_result", r#"fn step(s: String, go: bool) -> Result<String, String> {
    let t = if go { Ok(s) } else { Err(String::new()) };
    t
}
fn main() { let _ = step(String::new(), true); }"#, true);
    assert!(!other.contains("after either move"));
}

#[test]
fn a_guarded_arm_names_its_own_move_before_the_join() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "variant_arms", include_str!("../../scripts/attachment-tests/variant_arms.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    for (lane, subject) in [
        ("tree@L11-12:branch_line:", "left in the Split variant of tree"),
        ("tree@L12-13:branch_line:", "right in the Split variant of tree"),
        ("packet@L18-19:branch_line:", "The Text part of packet"),
        ("packet@L19-20:branch_line:", "The first field of Pair(…) in packet"),
    ] {
        let mut found = false;
        for node in doc.descendants().filter(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with(lane))) {
            for style in [replay::TEXT, replay::BRIEF] {
                let Some(text) = node.attribute(style).filter(|s| s.contains("moved out") || s.contains("Possible move")) else {continue};
                found = true;
                assert!(text.starts_with(subject) && !text.contains("may") && text.contains("moved out"), "{lane} {text}");
            }
        }
        assert!(found, "{lane}");
    }
    // After the join there are real unmoved paths. A successful
    // pattern move in one arm is no proof of an unconditional move.
    for trunk in ["packet@L21-22:line:", "s@L28-30:line:"] {
        let node = doc.descendants().find(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with(trunk))).unwrap();
        assert!(node.attribute(replay::TEXT).unwrap().contains("may"));
        assert!(node.attribute(replay::BRIEF).unwrap().contains("Possible"));
    }
}

#[test]
fn plain_words_for_a_returned_field() {
    // The return aggregate copies u.active, leaving that field set.
    check("struct_update_return", &[("u.active@L6:dot:",
        "The caller receives a copy of u.active in field active of the return value.",
        "The function returns a copy of u.active in field active of the return value.")],
        &["returns the a copy"]);
}

#[test]
fn plain_words_for_a_box_whose_payload_moved() {
    // The Neg arm moves out of *inner. Its allocation still needs freeing.
    check("vfix14c_nc14_expr_tree_eval", &[("inner@L18:dot:",
        "For the Neg variant, Rust frees the Box allocation for *inner without dropping its contents.",
        "For the Neg variant, only the Box allocation for *inner is freed.")],
        &["variant, Only the Box"]);
}

#[test]
fn plain_words_for_a_reference_in_an_option() {
    // Moving out of the Option on this edge is rejected with E0505.
    check("rv3_part_loan_titles", &[("s@b26_p2.v@L70-71:branch_line:partial_privilege/side1",
        "The value behind the Some part of s.v is immutably borrowed. You can’t change it or borrow it mutably here.",
        "No change or mutable borrow of the value behind the Some part of s.v.")],
        &["the original the Some", "the same value through the original"]);
}

#[test]
fn plain_words_for_a_borrow_via_another_reference() {
    // An inserted *through = 44 is rejected with E0506.
    check("aggregate_operand_loans_1657", &[("through@L38-41:line:",
        "*through is immutably borrowed here. You can’t change *through using through.",
        "*through is immutably borrowed. You can’t change *through using through.")],
        &["through through through"]);
}

#[test]
fn unnamed_replacement_after_two_indices() {
    // bb59 drops *_77. bb60 writes the String produced in bb56.
    // The first index alone is not the assignment destination.
    check("index_assign", &[("rows@L30:dot:",
        "Rust drops the old value in rows[0][0] before storing String::from’s result.",
        "Old value in rows[0][0] dropped. The assignment stores String::from’s result.")],
        &["old value in rows[0] before", "old value in grid[1][0]"]);
}

#[test]
fn unnamed_replacement_of_a_field() {
    // Only the second field of *(_14: &mut P) is destroyed.
    check("field_of_method_result_assign", &[("v@L8:dot:",
        "Rust drops the old value in v.last_mut().unwrap().s before storing the value moved from t.",
        "Old value in v.last_mut().unwrap().s dropped. The assignment stores the value moved from t.")],
        &["old value in v.last_mut().unwrap() before"]);
}

#[test]
fn unnamed_replacement_and_the_guard() {
    // In bb5 rustc drops *_5 (String). The destructor of the
    // RefMut guard is separate. Retain both.
    check("refcell_deref_assign_move", &[
        ("cell@L6:dot:", "Using the mutable RefCell borrow via cell, Rust drops the old value in *cell.borrow_mut() before storing the value moved from v.",
            "The write uses the RefMut from cell. Old value in *cell.borrow_mut() dropped. The assignment stores the value moved from v."),
        ("(temporary)@L6:dot:", "Rust drops the temporary RefMut guard here.", "RefMut guard")
    ], &["drops the old value in cell before"]);
}

#[test]
fn unnamed_replacement_follows_the_runtime_pointer_copy() {
    // DerefSeparator creates _95 = copy (*_37) and _98 = copy
    // (*_40) respectively. Neither drop destroys the outer vector.
    check("write_through_element_ref", &[
        ("names@L23:dot:", "Rust drops the old value in *names[0] before storing the value moved from s.",
            "Old value in *names[0] dropped. The assignment stores the value moved from s."),
        ("names@L24:dot:", "Rust drops the old value in *names[0] before storing String::from’s result.",
            "Old value in *names[0] dropped. The assignment stores String::from’s result."),
    ], &["old value in names[0] before"]);
}

#[test]
fn unnamed_replacement_of_a_static() {
    // _7 is the address of LOG. The source already has a dot.
    check("static_mut_write", &[("v@L20:dot:",
        "Rust drops the old value in LOG before storing the value moved from v.",
        "Old value in LOG dropped. The assignment stores the value moved from v.")],
        &["old value in v before"]);
}

#[test]
fn called_result_borrow_and_consumed_input() {
    // bb1 produces _3, bb2 borrows _3 as _2. The call takes
    // _2 and the tuple containing s. Its return ends loan 0.
    // The static Drop of _3 remains a use. No destructor survives.
    check("rv3_facts_review_1833", &[
        ("factory>@L238:fn:",
         "Rust borrows the callable returned by factory immutably until the call returns. The temporary goes out of scope. This function returns the call’s result.",
         "Immutable borrow of factory’s result until the call returns. The temporary leaves scope. The call’s result is returned."),
        ("s@b53_p7@L238:dot:", "s moves to the callable returned by factory. You can’t use s.",
         "s moved to the callable returned by factory. Unusable."),
    ], &["drops the callable returned by factory", "s moves to factory."]);
}

#[test]
fn called_result_does_not_consume_its_receiver() {
    // bb8 calls Fn with &_23. Here bb9 *does* keep a runtime
    // drop of _23. t went to adder, not to the returned callable.
    check("closure_field_call", &[
        ("m@L24:dot:",
         "Rust borrows the callable returned by adder immutably until the call returns. The temporary goes out of scope. m receives the call’s result.",
         "Immutable borrow of adder’s result until the call returns. The temporary leaves scope. m gets the call’s result."),
        ("(temporary)@L24:dot:", "Rust drops this temporary here.", "This temporary dropped."),
        ("t@L24:dot:", "t’s resource has moved into adder.", "t moved into adder."),
    ], &["t moves to the callable returned by adder", "adder’s result moves into"]);
}

#[test]
fn exhausted_iterators_can_both_have_produced_items() {
    // Both iter_mut calls yield one item. On the *terminal* visits
    // the switches in bb16 and bb27 select None.
    check("borrow_ends_from_facts_review", &[("v@L29:dot:owner_go_out_of_scope",
        "v goes out of scope.",
        "v goes out of scope.")],
        &["neither loop gets an item", "both iterators run out"]);
}

#[test]
fn exhausted_iterator_then_a_different_iterator_yields() {
    // bb4[3] -> bb6 is the None edge of the first next call.
    // bb16[6] supplies _37, bb17 selects Some and bb20[1] copies
    // its field into the second r (_42).
    check("aggregate_iterator_controls_agg7", &[("r@L22:dot:",
        "On each pass, r now holds the immutable reference copied from the iterator’s next item.",
        "On each pass, r gets the immutable reference copied from the iterator’s next item.")],
        &["one loop gets nothing", "neither loop gets an item", "another ends"]);
}

#[test]
fn loop_item_receipt_through_late_reference_binding() {
    // _23 = move ((_18 as Some).0: &mut String) at bb19[1].
    check("borrow_ends_from_facts_review", &[("x@L22:dot:",
        "On each pass, x now holds the mutable reference moved from the iterator’s next item.",
        "On each pass, x gets the mutable reference moved from the iterator’s next item.")],
        &["mutable reference copied from the iterator’s next item."]);
}

#[test]
fn loop_item_receipt_keeps_copy_type() {
    // _13 = copy ((_8 as Some).0: i32) at bb7[1].
    check("deferred_init_loop", &[("i@L10:dot:",
        "On each pass, i now holds a copy of the iterator’s next i32.",
        "On each pass, i gets a copy of the iterator’s next i32.")], &[]);
}

#[test]
fn loop_item_receipt_keeps_ownership() {
    // _17 = move ((_12 as Some).0: String) at bb13[1].
    check("for_element_move_forms", &[("w@b4_p1@L9:dot:",
        "On each pass, w now owns the String moved from the iterator’s next item.",
        "On each pass, w gets the String moved from the iterator’s next item.")], &[]);
}

#[test]
fn loop_item_receipt_keeps_the_copy_on_a_folded_mark() {
    // The read of the first iterator's Some payload at bb13[1]
    // copies an &String. It doesn't move the String out.
    check("shapes/cr_n19_oneline_loop", &[("x@b4_p1@L7:dot:",
        "x now holds the immutable reference copied from the iterator’s next item.",
        "x gets the immutable reference copied from the iterator’s next item.")],
        &["This copies the yielded immutable reference into x."]);
}

#[test]
fn exhausted_iterator_inside_an_outer_pass() {
    // bb23 tests the result of next for L27. Its None edge goes
    // through bb25 to bb27[6] on L30, still in the outer pass.
    check("for_head_moved_1129_1164", &[("row@L30:dot:",
        "When the loop on L27 runs out of items, row goes out of scope.",
        "When the loop on L27 runs out of items, row leaves scope.")],
        &["another doesn’t", "one iterator yields an item and another ends"]);
}

#[test]
fn exhausted_iterator_and_later_discriminant() {
    // The for loop yields two strings. The later while-let ends
    // on None from pop(). This is the third, exhausted visit.
    check("approx_loop_one_pass_853", &[("t@L21:dot:",
        "When iteration ends and Rust matches None, t now owns a String.",
        "When iteration ends and Rust matches None, t owns a String.")],
        &["When no item arrives"]);
}

#[test]
fn exhausted_iterator_and_a_later_condition() {
    // n1(2, true) enters the loop twice before s is set to "b".
    check("deferred_init_maybe_held_1036", &[("String::from>s@L17:arrow:move",
        "When the iterator ends and x is true, the value returned by String::from moves to s.",
        "When the iterator ends and x is true, move from String::from’s result to s.")],
        &["When no item arrives and x is true"]);
}

#[test]
fn all_scrutinee_variants_reach_their_own_drop() {
    // bb12 chooses bb9 without a drop, bb10 for (Two as .1), or
    // bb11 for the whole temporary. The last two both go to bb9.
    let all = "For One, Rust skips this temporary. For Two, Rust drops the second field of this temporary. For Other, Rust drops this temporary.";
    check("rv3_temporary_places",
        &[("(temporary)@b27_p6@L87:dot:", all, all)], &[]);
    let two = "For Ok, Rust skips this temporary. For Err, Rust drops this temporary.";
    check("scrutinee_temp_split_1386", &[("(temporary_2)@L122:dot:", two, two)], &[]);
}

#[test]
fn argument_fields_belong_to_values() {
    // The String returned by new is operand zero of the tuple moved
    // to Box::new. The function itself doesn't have a first field.
    check("rv3_owner_lines_1852", &[("Box::new>b@b10_p1@L34:fn:move",
        "The result of String::new moves into the first field of Box::new’s argument.",
        "Move from String::new’s result into the first field of Box::new’s argument.")],
        &["field of Box::new."]);
    check("known_bugs/1699_try_projected_place", &[("right@L78:dot:",
        "for the second field of drop’s argument.",
        "for the second field of drop’s argument.")], &["field of drop."]);
    check("known_bugs/1632_extend_field_loan", &[("e.1@L51:dot:",
        "for the second field of element 0 of extend’s argument.",
        "supplies the second field of element 0 of extend’s argument.")], &["element 0 of extend."]);
}

#[test]
fn slice_pattern_condition_before_a_written_comparison() {
    // bb9[5] tests the length required by [x, ..] on L23. On
    // bb17, x2 and the release both precede the L26 comparison.
    check("edition2024/progen_1906_2711_01_late_copy", &[
        ("first>x2@L26:arrow:copy",
            "When the L23 slice is nonempty and matching Some, x2 receives a copy",
            "When the L23 slice is nonempty and matching Some, copy from the payload"),
        ("x2>v@L26:arrow:static_die",
            "When the L23 slice is nonempty and matching Some, the immutable borrow of v ends here.",
            "When the L23 slice is nonempty and matching Some, the immutable borrow of v ends."),
    ], &["When the comparison is true and matching Some"]);
    check("crfix2_slice_from_end", &[("v@b3_p0>z@L6:arrow:",
        "When the L6 slice has 2+ elements, z receives an immutable reference",
        "When the L6 slice has 2+ elements, the last element of *v borrowed for z")], &[]);
}

#[test]
fn a_slice_element_borrow_keeps_both_preconditions() {
    // The iterator's None edge goes to the length test, then Ge(1)
    // selects [x, ..]. x borrows the first element of the result.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "slice_after_loop", r#"fn f(v: &mut Vec<String>) {
    for e in v.iter_mut() { e.push('!'); }
    if let [x, ..] = v.as_slice() {
        println!("{x}");
    }
}"#, false);
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| {
        n.attribute(replay::TEXT).is_some_and(|s| s.contains(
            "When the iterator ends and the L3 slice is nonempty, x receives an immutable reference to element 0 of the slice returned by as_slice."))
        && n.attribute(replay::BRIEF).is_some_and(|s| s.contains(
            "When the iterator ends and the L3 slice is nonempty, borrow of element 0 of the slice returned by as_slice for x."))
    }));
}

#[test]
fn static_declaration_has_its_own_literal_receipt() {
    // The successful static body writes its _0 on L1. main's L4
    // dereference is another body's operation on a different column.
    check("x09_static_item", &[
        ("hdr:GREETING", "GREETING, immutable static", "GREETING, immutable static"),
        ("GREETING@", "GREETING holds an immutable reference to a string literal.",
                      "GREETING holds an immutable reference to a string literal."),
        ("g@L4:dot:acquire", "g now holds a copy of the immutable reference in the static GREETING.",
                              "g gets a copy of static GREETING."),
    ], &["GREETING goes out of scope", "GREETING leaves scope"]);
    let dir = tempfile::tempdir().unwrap();
    let (_, records) = render(dir.path(), "x09_static_item");
    assert!(records.iter().any(|p| p["body"]==3 && p["fact"]["kind"]=="StaticInit"
        && p["fact"]["dest"]["id"]["local"]==0 && p["fact"]["value"]=="Literal"
        && p["mark"].as_str().is_some_and(|s|s.contains("@L1:dot:"))
        && p["witness"]=="Point(At(bb0[0]))"));
    assert!(records.iter().any(|p| p["body"]==4 && p["fact"]["kind"]=="StaticCopy"));
}

#[test]
fn static_declaration_call_and_array_belong_to_the_item() {
    // Rustc resolves AtomicUsize::new to Atomic::<usize>::new. The
    // qualifier in the written callee is also checked through typeck.
    check("static_column", &[
        ("hdr:TOTAL", "TOTAL, mutable static", "TOTAL, mutable static"),
        ("TOTAL@", "TOTAL initially holds a u32.", "TOTAL initially holds a u32."),
        ("HITS@", "HITS holds the result of AtomicUsize::new.", "HITS holds the result of AtomicUsize::new."),
        ("PRIMES@", "PRIMES holds an array with 3 elements.", "PRIMES holds an array with 3 elements."),
        ("ORIGIN@", "ORIGIN.x receives a constant.", "Store a constant in ORIGIN.x."),
    ], &["AtomicUsize::new&gt;caller", "Atomic::new supplies this function", "of the return value receives a constant"]);
    check("static_mut_write", &[
        ("LOG@", "LOG initially holds the result of Vec::new.", "LOG initially holds the result of Vec::new."),
    ], &["Vec::new&gt;caller", "The call to Vec::new supplies this function", "LOG goes out of scope"]);
}

#[test]
fn static_declaration_retains_block_identity() {
    // Two disjoint HIR items in main with the same spelling, _0 in
    // each initializer and different definition IDs.
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), "identity_static_columns");
    let doc = Document::parse(&svg).unwrap();
    let mut hashes = BTreeSet::new();
    for (body, line) in [(4,"3"),(5,"8")] {
        let receipt = records.iter().find(|p| p["body"]==body && p["fact"]["kind"]=="StaticInit").unwrap();
        let hash = receipt["fact"]["hash"].as_u64().unwrap().to_string();
        let nodes = doc.descendants().filter(|n|n.attribute("data-hash")==Some(&hash)).collect::<Vec<_>>();
        let header = nodes.iter().find(|n|n.attribute("data-rv-kind")==Some("header")).unwrap();
        let dot = nodes.iter().find(|n|n.attribute("data-rv-kind")==Some("dot")).unwrap();
        assert_eq!(header.attribute("x"),dot.attribute("cx"));
        assert_eq!(header.attribute(replay::TEXT),Some("VALUE, immutable static"));
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(dot.attribute(attr), Some("VALUE holds an i32."));
        }
        assert_eq!(dot.attribute("data-rv-line"),Some(line));
        assert!(hashes.insert(hash));
    }
}

#[test]
fn static_declaration_requires_a_visible_written_item() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "static_items", r#"const LIMIT: u32 = 17;
macro_rules! definitions { () => { static MADE: u32 = 3; } }
definitions!();
static PRIVATE: u32 = 1; // rustviz: hide
static mut TOTAL: u32 =
    5;
fn main() {
    let x = unsafe { TOTAL } + LIMIT;
    println!("{x}");
}"#, false);
    let receipts = side["records"].as_array().unwrap().iter().filter(|p|p["fact"]["kind"]=="StaticInit").collect::<Vec<_>>();
    assert_eq!(receipts.len(),1);
    assert_eq!(receipts[0]["fact"]["dest"]["name"],"TOTAL");
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n|n.attribute(replay::TEXT)==Some("TOTAL initially holds a u32.")
        && n.attribute("data-rv-line")==Some("4")));
    for name in ["LIMIT", "MADE", "PRIVATE"] {
        assert!(!svg.contains(&format!("hdr:{name}")));
    }
}

#[test]
fn temporary_receiver_ends_before_destruction() {
    // String::from returns _38. Borrow 3 ends on len's return
    // bb47[1] -> bb48[0]. The drop follows at bb48[2].
    check("unbound_temporary", &[(
        "String::from>(temporary_9)@L46:arrow:",
        "This temporary receives the value returned by String::from. len borrows this temporary immutably until the call returns.",
        "This temporary holds String::from’s result. len borrows it immutably for the call.",
    )], &["len borrows this temporary mutably"]);
}

#[test]
fn temporary_receiver_preparation_and_activation() {
    // _7 = &mut _8 at bb6[0]. The reservation activates at
    // next, bb6[2], and is out of scope on entry to bb7.
    check("match_scrutinee_move", &[(
        "into_iter>(temporary)@L5:arrow:",
        "This temporary holds into_iter’s result. next borrows this temporary mutably until the call returns.",
        "This temporary holds into_iter’s result. next borrows it mutably for the call.",
    )], &["next borrows this temporary immutably"]);
}

#[test]
fn temporary_receiver_remains_on_the_selected_path() {
    check("if_let_temp_exit_fork_1360", &[(
        "make>(temporary)@b13_p9@L120:arrow:",
        "When c is false, this temporary holds make’s result. pop borrows this temporary mutably until the call returns.",
        "When c is false, this temporary holds make’s result. pop borrows it mutably for the call.",
    )], &["When c is true, this temporary holds make’s result."]);
}

#[test]
fn temporary_receiver_in_a_method_chain() {
    // The shared reborrow through s and the mutable borrow of the
    // Chars iterator both end at next. Only the latter activates there.
    check("edition2024/progen_1906_2711_42_oracle_borrowed", &[
        ("map>caller@L13:fn:",
         "next borrows the Chars iterator mutably until it returns. The result of next goes to map.",
         "next borrows the Chars iterator mutably until it returns. next’s result goes to map."),
    ], &["borrow of the chars iterator. It lasts for the map call.", "mutably borrows *s",
          "map borrows the Chars iterator", "prepares a mutable borrow", "borrow prepared"]);
}

#[test]
fn temporary_receiver_reference_argument_ends_on_return() {
    check("unbound_temporary", &[(
        "String::from>(temporary_4)@L25:arrow:",
        "show receives an immutable reference to this temporary. This borrow ends when show returns.",
        "show borrows it immutably for the call.",
    )], &["show receives a mutable reference to this temporary"]);
}

#[test]
fn temporary_receiver_argument_is_live_after_the_call() {
    // buffer returns &str. Loan 1 remains live after bb4[2] and
    // expires on the successful switch edge bb6[0] -> bb7[0].
    check("rv3_review_value_results", &[(
        "String::from>(temporary)@b29_p2@L48:arrow:",
        "buffer receives a mutable reference to this temporary. This borrow ends when assert_eq! succeeds.",
        "buffer borrows it mutably until assert_eq! succeeds.",
    )], &["This borrow ends when buffer returns.", "buffer borrows it mutably for the call."]);
}

#[test]
fn returned_reference_extends_the_borrow_of_a_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render_source(dir.path(), "receiver_result", r#"fn make() -> String {
    String::from("Rust")
}
fn main() {
    let n = make().as_str().len();
    println!("{n}");
}"#, false);
    assert!(records["records"].as_array().unwrap().iter().any(|r|
        r["fact"]["callee"]=="make" && r["fact"]["via"]=="Temporary" &&
        r["interval"]["limit"]["Receiver"].is_null()));
    assert!(!svg.contains("as_str borrows this temporary immutably until the call returns."));
    assert!(!svg.contains("as_str borrows it immutably for the call."));
}

#[test]
fn moved_component_in_a_nested_argument() {
    // Body 27, bb19 builds [String; 2]. bb24 moves that array to
    // Arr.a, the Box to q and the last String to z. bb27 calls elem.
    check("rv3_table_titles_1848", &[
        ("String::new>@L92:fn:",
         "This call to String::new produces a temporary String. It moves into element 0 of field a of p in elem.",
         "String::new returns a temporary String. It moves into element 0 of field a of p in elem."),
        ("String::new>@L92:fn:",
         "It moves into element 1 of field a of p in elem.",
         "It moves into element 1 of field a of p in elem."),
        ("Box::new>@L92:fn:",
         "This call to Box::new produces a temporary Box. It moves into field q of p in elem.",
         "Box::new returns a temporary Box. It moves into field q of p in elem."),
        ("String::new>@L91:fn:",
         "It moves into field b of t in sibling_lent.", "It moves into field b of t in sibling_lent."),
    ], &["Box. It moves into field z", "String. It moves into field q", "field a of elem."]);
}

#[test]
fn moved_component_in_an_enum_argument() {
    // bb1[0] is Some(move _3), bb2[1] moves the Option to f.
    check("edition2024/if_let_chain_else_try_moved", &[(
        "String::from>@L21:fn:",
        "This call to String::from produces a temporary String. It moves into the Some value for x in f.",
        "String::from returns a temporary String. It moves into the Some value for x in f.",
    )], &["String. It moves to f.", "It moves into the None"]);
}

#[test]
fn moved_components_in_the_iterator_receiver() {
    // The inner call consumes _17, built from move _18 and move _19.
    check("p4_iterator_storage", &[(
        "into_iter>inner@L38:arrow:",
        "On each pass, each Trace moves into the array. The array moves to into_iter. inner receives the value returned by into_iter.",
        "On each pass, each Trace moves into the array. The array moves to into_iter. inner gets into_iter’s result.",
    )], &["On each pass, Each Trace"]);
}

#[test]
fn qualified_call_keeps_case_in_the_return() {
    check("c6_08_let_else", &[(
        "String::from>caller@L3:arrow:",
        "When Rust matches None, the call to String::from supplies this function’s return value.",
        "When Rust matches None, String::from’s result is returned.",
    )], &["string::from"]);
}

#[test]
fn qualified_call_keeps_case_on_a_constructor() {
    check("vfix2_list_append_cursor", &[(
        "val>Box::new@L13:fn:",
        "After the loop ends on None, Box::new receives List { … }.",
        "After the loop ends on None, Box::new receives List { … }.",
    )], &["box::new"]);
}

#[test]
fn qualified_call_keeps_case_in_temporary_receipts() {
    check("destructuring_assign_branches_1253", &[(
        "String::new>@L30:fn:",
        "When c is false and d is false, this call to String::new produces a temporary String.",
        "When c is false and d is false, String::new returns a temporary String.",
    )], &["string::new"]);
}

#[test]
fn qualified_call_keeps_case_as_the_lender() {
    check("branch_extended_temp_1397", &[(
        "(temporary)@b9_p0@L30:dot:",
        "When c is true, r receives an immutable reference to String::from’s result.",
        "When c is true, String::from’s result borrowed for r (immutable).",
    )], &["string::from", "string::new"]);
}

#[test]
fn adjacent_receiver_on_an_iterator_chain() {
    // Borrow _10 into _9 at bb9[0], activate at bb9[2]. Only _8,
    // not the reference to the iterator, flows to unwrap at bb10[1].
    check("rv3_1935_17", &[(
        "unwrap>m@L4:arrow:",
        "next borrows the IterMut iterator mutably until it returns. m receives unwrap’s mutable reference, with next’s result moved into unwrap.",
        "next borrows the IterMut iterator mutably until it returns. m gets unwrap’s result (move next’s result to unwrap).",
    )], &["It lasts for the unwrap call.", "mutable borrow of v’s iterator."]);
}

#[test]
fn adjacent_receiver_keeps_the_copy_and_move_apart() {
    check("holder_moved_into_call_1448", &[
        ("unwrap>c@b3_p0@L8:arrow:",
         "next borrows the Map iterator mutably until it returns. c receives unwrap’s immutable reference, with next’s result passed to unwrap.",
         "next borrows the Map iterator mutably until it returns. c gets unwrap’s result (pass next’s result to unwrap)."),
        ("unwrap>c@b6_p1@L27:arrow:",
         "next borrows the Copied iterator mutably until it returns.",
         "next borrows the Copied iterator mutably until it returns."),
    ], &["next’s result moved into unwrap."]);
}

#[test]
fn adjacent_receiver_borrow_ends_at_the_method_return() {
    // The receiver of to_string is _11 = &_12, loan 2. The distinct
    // loan of p for see has already ended at bb2[0].
    check("rv3_issues/1765_two_phase_multiline_insert", &[(
        "to_string>(temporary)@L5:arrow:",
        "to_string borrows see’s result immutably for the call. This temporary receives the value returned by to_string.",
        "to_string borrows see’s result immutably for the call. This temporary holds to_string’s result.",
    )], &["to_string borrows p", "see borrows to_string’s result"]);
}

#[test]
fn plain_borrow_orders_the_call_after_the_receiver() {
    check("m_15_struct_vec_field_method", &[(
        "self.items@L7:dot:",
        "push borrows self.items mutably until the call returns.",
        "Mutable borrow of self.items for push until return.",
    )], &["prepares to borrow", "Prepare a mutable borrow"]);
}

#[test]
fn plain_borrow_of_an_argument_joins_the_call() {
    check("aggregate_hold_end_1941", &[(
        "moved.0@L198:dot:",
        "This call borrows *moved.0 mutably. The mutable borrow of *moved.0 ends when read_mut returns.",
        "Mutable borrow of *moved.0 for the call. The mutable borrow of *moved.0 ends on return from read_mut.",
    )], &["prepares to borrow", "Prepare a mutable borrow"]);
}

#[test]
fn plain_borrow_at_aggregate_construction() {
    check("aggregate_operand_loans_1657", &[(
        "p@b17_p0@L9:dot:",
        "Rust borrows *p mutably as the reference enters the new value.",
        "Mutable borrow of *p during construction.",
    )], &["prepares to borrow", "Prepare a mutable borrow"]);
}

#[test]
fn plain_borrow_while_a_later_argument_is_evaluated() {
    check("crfix2_twophase_multirow", &[(
        "v@L5-6:line:",
        "insert on L5 needs to borrow v mutably. You can’t move it, change it or borrow it mutably here.",
        "insert needs to borrow v mutably. You can’t move it, change it or borrow it mutably.",
    )], &["prepares to borrow", "Prepare a mutable borrow"]);
}

#[test]
fn plain_borrow_in_a_write_macro() {
    check("derive_debug", &[(
        "out@L17:dot:",
        "write! needs to borrow *out mutably.",
        "Mutable borrow of *out for write!.",
    )], &["prepares a mutable borrow", "Prepare a mutable borrow"]);
}

#[test]
fn pointer_arguments_have_two_different_endpoints() {
    // b3. Loan 2 is gone at bb3[6]. Loan 4 lives from bb3[8]
    // through the address at [9], not across the call at [10].
    check("identity_cell_ptr", &[
        ("b@L8:dot:",
         "The immutable borrow of b ends as Rust uses r to form the first raw pointer for std::ptr::eq. Rust borrows b immutably until it forms the second raw pointer for std::ptr::eq.",
         "The immutable borrow of b ends at the first raw pointer from r for std::ptr::eq. b borrowed immutably until the second raw pointer for std::ptr::eq is ready."),
        ("r@L8:dot:",
         "The last direct use of the current reference in r forms the first raw pointer for std::ptr::eq.",
         "Last direct use of the current reference in r for the first raw pointer for std::ptr::eq."),
    ], &["The immutable borrow of b ends here.", "borrow of b ends when eq returns"]);
}

#[test]
fn pointer_arguments_keep_the_original_holder_after_swap() {
    // y was the original holder. At bb1[11] the operand is *r.
    check("identity_swap", &[
        ("b@L9:dot:",
         "The immutable borrow of b created for y ends as Rust uses r to form the first raw pointer for std::ptr::eq.",
         "The immutable borrow of b created for y ends at the first raw pointer from r for std::ptr::eq."),
        ("r@L9:dot:",
         "The last direct use of r forms the first raw pointer for std::ptr::eq. Indirect uses count separately.",
         "Last direct use of r for the first raw pointer for std::ptr::eq. Indirect uses count separately."),
    ], &["second raw pointer from r"]);
}

#[test]
fn pointer_arguments_do_not_swap_tuple_positions() {
    check("identity_tuple", &[(
        "b@L7:dot:",
        "The immutable borrow of b created for x.1 ends as Rust uses r to form the first raw pointer for std::ptr::eq.",
        "The immutable borrow of b created for x.1 ends at the first raw pointer from r for std::ptr::eq.",
    )], &["borrow of b created for x.0"]);
}

#[test]
fn pointer_arguments_distinguish_an_earlier_borrow_still_live_at_return() {
    // The address of q on L16 ends loan 11. Loan 8 from L13
    // instead ends on bb3[14] -> bb5[0], the normal call edge.
    check("alias_d_other", &[(
        "q@L16:dot:",
        "Rust borrows q immutably until it forms the second raw pointer for std::ptr::eq. The immutable borrow of q from L13 ends when eq returns.",
        "q borrowed immutably until the second raw pointer for std::ptr::eq is ready. The immutable borrow of q from L13 ends on return from eq.",
    )], &["borrow of q from L16 ends when eq returns","On this path, Rust borrows q"]);
}

#[test]
fn pointer_arguments_keep_two_comparisons_distinct() {
    // The two separate &input expressions feed operand two of
    // different calls and have different BorrowSet entries.
    check("rv3_return_provenance", &[
        ("input@L22:dot:",
         "until it forms the second raw pointer for std::ptr::eq(result, &amp;input).",
         "until the second raw pointer for std::ptr::eq(result, &amp;input) is ready."),
        ("input@L22:dot:",
         "until it forms the second raw pointer for std::ptr::eq(same, &amp;input).",
         "until the second raw pointer for std::ptr::eq(same, &amp;input) is ready."),
    ], &["std::ptr::eq(unknown, &amp;input)"]);
}

#[test]
fn pointer_arguments_require_the_shared_payload_and_written_call() {
    check("rv3_1957_shared_payload_swap", &[(
        "b@b5_p2@L41:dot:",
        "Rust borrows b immutably until it forms the second raw pointer for std::ptr::eq.",
        "b borrowed immutably until the second raw pointer for std::ptr::eq is ready.",
    )], &["raw pointer for swap"]);
}

#[test]
fn pointer_arguments_require_the_actual_comparison_item() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "local_eq", r#"
mod ptr {
    pub fn eq(_: *const i32, _: *const i32) -> bool { false }
}
fn main() {
    let x = 1;
    let y = 2;
    assert!(!ptr::eq(&x, &y));
}
"#, false);
    assert!(!svg.contains("raw pointer for ptr::eq"));
}

#[test]
fn question_operand_from_callable_local() {
    // The object (_4 via _7) and the result (_6 via bb1[2])
    // are different moves. Only the latter supplies Try::branch.
    check("rv3_closure_call_results", &[
        ("c@b19_p7>c@L75:fn:", "The result of c moves to the ? operator.", "Move from c’s result to the ? operator."),
        ("c@b23_p9>c@L95:fn:",
         "The result of c moves to the ? operator. If the result is Err, ? returns an error to the caller.",
         "Move from c’s result to the ? operator. If the result is Err, ? returns Err."),
        ("c@b25_p10>c@L103:fn:", "The result of c moves to the ? operator.", "Move from c’s result to the ? operator."),
    ], &["the result of call_once", "move from call_once"]);
}

#[test]
fn question_operand_preserves_copy_and_paths() {
    check("try_after_fnonce_call_1136", &[
        ("g>g@L28:fn:", "The result of g moves to the ? operator.", "Move from g’s result to the ? operator."),
        ("k>n@L29:fn:",
         "The result of k goes to the ? operator. When one ? succeeds and the next fails, ? returns an error to the caller.",
         "Transfer of k’s result to the ? operator. When one ? succeeds and the next fails, ? returns Err."),
    ], &["the result of k moves", "Move from k’s result to the ? operator."]);
}

#[test]
fn question_in_repeated_macro_argument() {
    check("checked_only_macro_residual_1929", &[
        ("tail>@L14:fn:", "In the twice! macro, Rust skips this call to tail.", "Rust skips this call to tail."),
        ("tail>@L14:fn:", "In the twice! macro, Rust checks the result of tail.", "Rust checks the result of tail."),
        ("↩@L14:fn:", "In the twice! macro, this early return is skipped.", "If tail returns None in the twice! macro, this function returns None."),
        ("owner@L14:dot:", "If tail returns None in the twice! macro, owner goes out of scope and Rust drops it.", "In the twice! macro, the skipped exit doesn’t drop owner."),
    ], &["FromResidual::from_residual", "goes to branch."]);
}

#[test]
fn question_requires_proof_that_the_test_skips_the_call() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "conditional_expansion", r#"
macro_rules! check {
    ($test:expr, $tail:expr) => {{
        'skip: { if $test { break 'skip; } $tail?; }
        $tail?;
    }}
}
fn get() -> Option<()> { Some(()) }
fn checked(test: bool, x: String) -> Option<()> {
    check!(test, get());
    drop(x);
    Some(())
}
"#, false);
    assert!(!svg.contains("Rust skips this call to get."));
    assert!(!svg.contains("the skipped exit"));
    assert!(!svg.contains("this early return is skipped"));
}

// Require the words on the painted sides as well as the central
// polygon. A shared source row can have several different live arms.
fn check_field_gap(svg: &str, id: &str, leg: &str, long: &str, short: &str) {
    let doc = Document::parse(svg).unwrap();
    let mut center = false;
    for node in doc.descendants().filter(|n| {
        n.attribute("data-rv-id").is_some_and(|x| x.starts_with(id) && !x.contains("_gray"))
            && n.attribute("data-rv-mark").is_some_and(|m| {
                m.split(';').any(|s| s.strip_prefix("g=") == Some(leg))
            })
    }) {
        let mark = node.attribute("data-rv-id").unwrap();
        center |= !mark.contains('/');
        for (attr, expected) in [(replay::TEXT, long), (replay::BRIEF, short)] {
            let actual = node.attribute(attr).unwrap();
            assert!(actual.contains(expected), "{mark} {leg} {attr} {actual} needs {expected}");
        }
    }
    assert!(center, "no stroke {id} on {leg}");
}

#[test]
fn incoming_fields_match_one_line_arms() {
    for src in [
        include_str!("../../scripts/attachment-tests/review29/r0.rs"),
        include_str!("../../scripts/attachment-tests/review29/r0_two.rs"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(d.path(), "arms", src, true);
        check_field_gap(&svg, "p@L5-6:branch_line:", "23.0",
            "p.a was moved out, so you can’t use p as a whole. You can still read p.b.",
            "p.a moved out. p.b still usable.");
        check_field_gap(&svg, "p@L6-7:branch_line:", "23.1",
            "p.b was moved out, so you can’t use p as a whole. You can still read p.a.",
            "p.b moved out. p.a still usable.");
    }
}

#[test]
fn incoming_fields_keep_tuple_positions() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "tuple",
        include_str!("../../scripts/attachment-tests/review29/r0_tuple.rs"), true);
    check_field_gap(&svg, "t@L6-7:branch_line:", "23.2",
        "t.2 was moved out, so you can’t use t as a whole. You can still read t.0 and t.1.",
        "t.2 moved out. t.0 and t.1 still usable.");
    check_field_gap(&svg, "t@L8-9:line:", "",
        "t.0, t.1, or t.2 may have been moved out.", "Possible move of t.0, t.1, or t.2.");
}

#[test]
fn incoming_fields_distinct_enum_operands() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "enum",
        include_str!("../../scripts/attachment-tests/review29/r0_enum.rs"), true);
    check_field_gap(&svg, "e@L4-5:branch_line:", "6.0",
        "The first field of A(…) in e may have been moved out.", "Possible move of the first field of A(…) in e.");
    check_field_gap(&svg, "e@L5-6:branch_line:", "6.1",
        "The second field of A(…) in e may have been moved out.", "Possible move of the second field of A(…) in e.");
    check_field_gap(&svg, "e@L6-7:line:", "",
        "The first or second field of A(…) in e may have been moved out.", "Possible move of the first or second field of A(…) in e.");
}

#[test]
fn incoming_fields_neighbour_moves_whole() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "whole",
        include_str!("../../scripts/attachment-tests/review29/r0_whole.rs"), true);
    check_field_gap(&svg, "p@L5-6:branch_line:", "21.0",
        "p.a was moved out, so you can’t use p as a whole. You can still read p.b.",
        "p.a moved out. p.b still usable.");
}

#[test]
fn incoming_fields_nested_if_without_else() {
    for (src, mark) in [
        (include_str!("../../scripts/attachment-tests/review29/r1.rs"), "o@L7-8:branch_line:"),
        (include_str!("../../scripts/attachment-tests/review29/r1_short.rs"), "o@L5-6:branch_line:"),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(d.path(), "conditional", src, true);
        check_field_gap(&svg, mark, "16.0",
            "The String in o may have been moved out. You can’t use o as a whole.",
            "Possible move of the String in o. No whole use of o.");
    }
}

#[test]
fn incoming_fields_exclusive_moves_and_surviving_sibling() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "join",
        include_str!("../../scripts/attachment-tests/review29/r3.rs"), true);
    check_field_gap(&svg, "p@L8-9:line:", "",
        "p.a or p.b may have been moved out. You can’t use p as a whole. You can still read p.c.",
        "Possible move of p.a or p.b. No whole use of p. p.c still usable.");
}

#[test]
fn incoming_fields_exclusive_variants() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "variants",
        include_str!("../../scripts/attachment-tests/review29/r3_variant.rs"), true);
    check_field_gap(&svg, "s@L10-11:line:", "",
        "label in the Square variant of s or the Circle part of s may have been moved out.",
        "Possible move of label in the Square variant of s or the Circle part of s.");
}

#[test]
fn incoming_fields_mixed_certainties() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "fields_maybe_all_moved_1583");
    check_field_gap(&svg, "p@L17-18:line:", "",
        "p.b was moved out. p.a may have been moved out.", "p.b moved out. Possible move of p.a.");
    let (svg, _) = render(d.path(), "struct_last_field_moved_in_arms_1541");
    check_field_gap(&svg, "q@L29-30:branch_line:", "12.0",
        "q.a and q.b were moved out.", "q.a and q.b moved out.");
}

#[test]
fn incoming_fields_independent_conditions() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1666_struct_last_move_in_arms");
    check_field_gap(&svg, "o@b9_p0@L8-9:line:", "",
        "o.x may have been moved out. o.p.a may have been moved out.",
        "o.x may have been moved out. Possible move of o.p.a.");
    let (svg, _) = render(d.path(), "scope_drop_review");
    check_field_gap(&svg, "p@b17_p0@L31-32:line:", "",
        "The Ok part of p.answer may have been moved out. p.other may have been moved out.",
        "The Ok part of p.answer may have been moved out. Possible move of p.other.");
}

#[test]
fn incoming_fields_move_together_under_different_parents() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1728_struct_nested_maybe_moves");
    check_field_gap(&svg, "p@b11_p2@L22-24:line:", "",
        "p.i.a, p.i.b, and p.z may have been moved out.", "p.i.a, p.i.b, and p.z may have been moved out.");
}

#[test]
fn incoming_fields_long_trace_starts_after_move() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rtfix1_rt40_tuple_partial_move_branch_drop");
    check_field_gap(&svg, "tup@L8-11:line:", "",
        "tup.0 was moved out. tup.1 may have been moved out. You can’t use tup as a whole. You can still read tup.2.",
        "tup.0 moved out. Possible move of tup.1. No whole use of tup. tup.2 still usable.");
    let (svg, _) = render(d.path(), "rv3_issues/1804_rest_needs_no_drop_nested");
    check_field_gap(&svg, "t@b6_p1@L12-14:line:", "",
        "t.1 was moved out. t.0 may have been moved out.", "t.1 moved out. Possible move of t.0.");
}

#[test]
fn assertion_cleanup_is_not_a_second_source_branch() {
    // The rustc loan ends at the assertion success edge and, on
    // failure, as assert_failed unwinds. Retain both checks.
    check("book/c15_03_ref_deref", &[
        ("x@L5:dot:", "The immutable borrow of x created for y ends here.", "The immutable borrow of x created for y ends."),
        ("y@L5:dot:", "The immutable reborrow through y ends here.", "The immutable reborrow through y ends."),
    ], &["ends here on both paths", "ends on both paths"]);
    let dir = tempfile::tempdir().unwrap();
    let (_, a) = render(dir.path(), "book/c13_06_iter_map_collect");
    let end = a.iter()
        .find(|p| p["mark"].as_str().unwrap().starts_with("v2@L4:dot:") && p["fact"]["kind"]=="End").unwrap();
    assert_eq!(end["assertion_end"], "assert_eq");
    assert!(end["witness"].as_str().unwrap().starts_with("Union([Edge("));
    assert_eq!(end["witness"].as_str().unwrap().matches("Edge(").count(),2);
    assert_eq!(end["explain"], "The immutable borrow of v2 ends here.");
    assert_eq!(end["brief"], "The immutable borrow of v2 ends.");
}

fn paired_wording(src: &str, expected: &[(&str, &str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), "paths", src, true);
    let doc = Document::parse(&svg).unwrap();
    for &(mark, explain, brief) in expected {
        assert!(doc.descendants().any(|n|
            n.attribute("data-rv-id").is_some_and(|id|id.starts_with(mark))
                && n.attribute(replay::TEXT).is_some_and(|s|s.contains(&replay::escape(explain)))
                && n.attribute(replay::BRIEF).is_some_and(|s|s.contains(&replay::escape(brief)))),
            "missing wording on {mark}: {explain} / {brief}");
    }
    for gap in audit["unproved"].as_array().unwrap() {
        assert_ne!(gap["reason"], "recheck: missing path condition");
    }
}

#[test]
fn source_path_outer_exit_and_fallthrough() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_label.rs"), &[
        ("a@L7:dot:exit_path_drop",
         "When i * j == 2, a goes out of scope. Its resource is dropped.",
         "When i * j == 2, a goes out of scope. Resource dropped."),
        ("b@L7:dot:exit_path_drop",
         "When i * j == 2, b goes out of scope. Its resource is dropped.",
         "When i * j == 2, b goes out of scope. Resource dropped."),
        ("a@L8:call:",
         "On each pass where (i * j == 2) is false, len borrows a immutably.",
         "On each pass where (i * j == 2) is false, immutable borrow of a for len."),
    ]);
}

#[test]
fn source_path_later_loop() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_loops.rs"), &[
        ("s@L9:dot:exit_path_drop",
         "When j == 1, s goes out of scope.", "When j == 1, s goes out of scope."),
        ("s>drop@L10:arrow:",
         "On each pass where (j == 1) is false, move from s to drop.",
         "On each pass where (j == 1) is false, move from s to drop."),
    ]);
}

#[test]
fn source_path_two_loan_ends_in_one_hover() {
    let mark = "(temporary_2)@L4:dot:";
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_pair.rs"), &[
        (mark,
         "In the None arm, the immutable borrow of make’s result ends here.",
         "In the None arm, the immutable borrow of make’s result ends."),
        (mark,
         "In the Some(y) arm, the immutable borrow of make’s result ends when len returns.",
         "In the Some(y) arm, the immutable borrow of make’s result ends on return from len."),
    ]);
}

#[test]
fn source_path_wildcard_after_several_patterns() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_match.rs"), &[
        ("v>drop@L6:arrow:", "In the _ arm, move from v to drop.", "In the _ arm, move from v to drop."),
    ]);
    // The call in the wildcard arm on L6 returns into bb7.
    // s is still live during the call. It is dropped at the
    // function's closing brace on L8, after the match.
    let src = include_str!("../../scripts/attachment-tests/routes/r2_early.rs");
    paired_wording(src, &[("s@L8:dot:",
        "When the _ arm runs, s goes out of scope. Its resource is dropped.",
        "When the _ arm runs, s goes out of scope. Resource dropped.")]);
    let data = pass_example("r2_early", src);
    check_loop_drop(&data, "s@L8:dot:", "bb7[1]", "s", "When the _ arm runs, ");
}

#[test]
fn source_path_break_value_in_a_loop_with_conditional_entry() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_value_after.rs"), &[
        ("tmp@L7:dot:exit_path_drop",
         "When i == n, tmp goes out of scope.", "When i == n, tmp goes out of scope."),
        ("tmp@L9:dot:move",
         "On each pass where (i == n) is false, tmp’s resource has moved into drop. You can’t use tmp.",
         "On each pass where (i == n) is false, tmp moved into drop. Unusable."),
    ]);
}

#[test]
fn source_path_several_break_values() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_value.rs"), &[
        ("tmp@L9:dot:move",
         "When i != 100 and (i == n) is false, tmp’s resource has moved into drop. You can’t use tmp.",
         "When i != 100 and (i == n) is false, tmp moved into drop. Unusable."),
    ]);
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_break.rs"), &[
        ("tmp@L11:dot:",
         "When (i == n) is false and i <= 100, tmp goes out of scope.",
         "When (i == n) is false and i <= 100, tmp leaves scope."),
        ("tmp@L11:dot:",
         "On either break, tmp goes out of scope.",
         "On either break, tmp leaves scope."),
    ]);
}

#[test]
fn source_path_direct_method_condition_and_prerequisite() {
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_test.rs"), &[
        ("o@L3:dot:exit_path_drop",
         "When o.is_none() is true, o goes out of scope. Its resource is dropped.",
         "When o.is_none() is true, o goes out of scope. Resource dropped."),
        ("make>(temporary)@L4:arrow:",
         "When o.is_none() is false, this temporary receives the value returned by make.",
         "When o.is_none() is false, this temporary holds make’s result."),
    ]);
    paired_wording(include_str!("../../scripts/attachment-tests/routes/r2_value_after.rs"), &[
        ("result@L12:dot:duplicate",
         "When n.checked_sub(1).is_none() is false and i == n, the return value receives a copy of result.",
         "When n.checked_sub(1).is_none() is false and i == n, store a copy of result in the return value."),
    ]);
}

#[test]
fn source_path_two_nested_exits() {
    paired_wording(include_str!("../../rustviz-plugin/tests/crfix3_labeled_continue_break.rs"), &[
        // bb17 takes the unequal edge to bb20. The positive
        // comparison there breaks the outer loop and drops _14.
        ("row@L10:dot:exit_path_drop",
            "When (j == i) is false and j > 1, row goes out of scope. Its resource is dropped.",
            "When (j == i) is false and j > 1, row goes out of scope. Resource dropped."),
    ]);
    paired_wording(include_str!("../../rustviz-plugin/tests/for_iterator_break_outer.rs"), &[
        ("s@b3_p0@L6:dot:exit_path_drop", r#"In the if s == "a" branch, s goes out of scope."#,
            r#"In the if s == "a" branch, s goes out of scope."#),
    ]);
    check("else_if_chain_in_left_arm_1539", &[
        ("o@b7_p1@L58:dot:exit_path_drop", "In the if o.is_some() branch, o goes out of scope.",
            "In the if o.is_some() branch, o goes out of scope."),
    ], &[]);
}

#[test]
fn source_path_direct_call_in_loop() {
    check("p4_loop_continuation", &[
        ("value@b10_p1@L51:dot:move",
         "On each pass where done() is false, value’s resource has moved into drop. You can’t use value until you assign it a new value.",
         "On each pass where done() is false, value moved into drop. Unusable until reassigned."),
    ], &[]);
}

#[test]
fn source_path_keeps_the_two_flag_checks_on_longer_paths() {
    paired_wording(include_str!("../../rustviz-plugin/tests/exit_maybe_init_1436.rs"), &[
        ("s@b6_p2@L46:dot:exit_path_drop",
         "In the if x > 3 branch, Rust checks a drop flag and drops s only if it still holds a value.",
         "In the if x > 3 branch, s dropped if initialized."),
        ("s@b6_p2@L49:dot:owner_go_out_of_scope",
         "On each pass where x <= 2 and x <= 3, Rust checks a drop flag and drops s only if initialized.",
         "On each pass where x <= 2 and x <= 3, s dropped if initialized."),
    ]);
    // Keep both decisions even though they cannot simultaneously
    // describe this x. Name the written branch on the drawing.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "exit_maybe_init_1436");
    let drop = rows.iter().find(|p| p["witness"]=="Point(At(bb21[3]))"
        && p["mark"]=="s@b6_p2@L46:dot:exit_path_drop").unwrap();
    let chain = &drop["cue"]["ExitBranch"]["chain"]["All"];
    assert_eq!(chain[1][2]["Comparison"]["written"], "x > 2");
    assert_eq!(chain[1][2]["Comparison"]["value"], false);
    assert_eq!(chain[2][2]["Comparison"]["written"], "x > 3");
    assert_eq!(chain[2][2]["Comparison"]["value"], true);
}

#[test]
fn source_path_keeps_a_refill_fact_with_a_longer_loop_test() {
    paired_wording(include_str!("../../rustviz-plugin/tests/p4_loop_review.rs"), &[
        ("s@b11_p1@L53:dot:acquire",
         "On each pass where stop() is false, s again owns a String from String::from (requires mut on s). This write runs no destructor for s.",
         "On each pass where stop() is false, s gets a new String from String::from (requires mut on s). No destructor for s."),
    ]);
}

#[test]
fn source_path_distinguishes_repeated_comparison() {
    paired_wording(include_str!("../../rustviz-plugin/tests/geometry_1907/rv3_1907_1127_32_arrow_along_leg.rs"), &[
        ("s@b10_p2@L19:dot:mutable_lend",
         "When s.len() > 1 tests false then true, the mutable borrow of s starts here",
         "When s.len() > 1 tests false then true, s borrowed (mutable"),
    ]);
}

#[test]
fn source_path_two_question_marks_in_one_iteration() {
    paired_wording(include_str!("../../rustviz-plugin/tests/known_bugs/1736_try_call_arguments.rs"), &[
        ("b@b7_p1@L34:dot:duplicate",
         "On each pass where two ? operations succeed, this copies the success value from ?.",
         "On each pass where two ? operations succeed, copy from the success value from ?."),
        ("local@L34:dot:exit_path_drop",
         "When one ? succeeds and another fails, local goes out of scope. Its resource is dropped.",
         "When one ? succeeds and another fails, local goes out of scope. Resource dropped."),
    ]);
}

#[test]
fn source_path_nested_wildcards_require_both_discriminating_tests() {
    paired_wording(include_str!("../../rustviz-plugin/tests/one_line_nested_fork_1278.rs"), &[
        ("h@b10_p6>a@b10_p5@L44:arrow:move",
         "When m != 0 and n != 0, move from h to a.",
         "When m != 0 and n != 0, move from h to a."),
        ("g@b10_p6>a@b10_p5@L44:arrow:move",
         "When m != 0 and n == 0, move from g to a.",
         "When m != 0 and n == 0, move from g to a."),
    ]);
}

#[test]
fn static_access_keeps_read_and_write_together() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/update.rs"), &[
        ("COUNT@L4:note",
         "This copies the value in the static COUNT. This assignment writes a new value to the static COUNT.",
         "Copy from the static COUNT. Write to the static COUNT."),
        ("COUNT@L8:note",
         "This copies the value in the static COUNT. This assignment writes a new value to the static COUNT.",
         "Copy from the static COUNT. Write to the static COUNT."),
    ]);
}

#[test]
fn static_access_follows_the_unsizing_receiver() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/update.rs"), &[
        ("len>n@L9:arrow:copy", "len borrows the static WORDS immutably.", "len borrows the static WORDS immutably."),
        ("iter>@L10:fn:call", "iter borrows the static WORDS immutably.", "iter borrows the static WORDS immutably."),
    ]);
}

#[test]
fn static_access_keeps_distinct_stores_and_their_conditions() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/paths.rs"), &[
        ("SCORE@L5:note",
         "When flag is true, this copies the value in the static SCORE. This assignment writes a new value to the static SCORE.",
         "When flag is true, copy from the static SCORE. Write to the static SCORE."),
        ("SCORE@L7:note", "In the else branch, this assignment writes a new value to the static SCORE.",
         "In the else branch, write to the static SCORE."),
        ("iter>it@L9:arrow:move", "iter borrows the static PRIMES immutably.", "iter borrows the static PRIMES immutably."),
        ("len>caller@L11:arrow:copy", "len borrows the static PRIMES immutably.", "len borrows the static PRIMES immutably."),
    ]);
}

#[test]
fn static_access_follows_the_same_allocation_across_repeated_assignments() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/same_line.rs"), &[
        ("A@L6:note", "This assignment writes a new value to the static A.", "Write to the static A."),
        ("B@L6:note", "This assignment writes a new value to the static B.", "Write to the static B."),
        ("A@L7:note", "This copies the value in the static A.", "Copy from the static A."),
        ("C@L7:note", "This copies the value in the static C.", "Copy from the static C."),
        ("A@L8:note", "Another assignment writes a new value to the static A.", "Another write to the static A."),
    ]);
}

#[test]
fn static_access_keeps_the_defining_module() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/shadow.rs"), &[
        ("ITEM@L9:note", "This assignment writes a new value to the static one::ITEM.", "Write to the static one::ITEM."),
        ("ITEM@L10:note", "This assignment writes a new value to the static two::ITEM.", "Write to the static two::ITEM."),
    ]);
}

#[test]
fn static_access_field_and_reference_target_are_different_places() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/fields.rs"), &[
        ("CURRENT@L5:note", "This assignment writes a new value to CURRENT.value.", "Write to CURRENT.value."),
        ("TEXT@L6:note", "len borrows the value behind TEXT.name immutably.", "len borrows the value behind TEXT.name immutably."),
    ]);
}

#[test]
fn static_access_replaces_the_old_owner() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/stores.rs"), &[
        ("LOG@L5:note",
         "The old value in the static LOG is dropped. Move from v to the static LOG.",
         "Old value in the static LOG dropped. Move from v to the static LOG."),
        ("OTHER@L6:note",
         "The old value in the static OTHER is dropped. This assignment writes a new value to the static OTHER.",
         "Old value in the static OTHER dropped. Write to the static OTHER."),
    ]);
}

#[test]
fn static_access_interior_mutability_uses_an_immutable_borrow() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/borrow.rs"), &[
        ("HITS@L7:note", "fetch_add borrows the static HITS immutably.", "fetch_add borrows the static HITS immutably."),
    ]);
}

#[test]
fn projected_receiver_uses_the_field_and_exact_call() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/receiver.rs"), &[
        ("cfg>(temporary)@L4:arrow:move",
         "len borrows this temporary’s name field immutably until the call returns.",
         "len borrows this temporary’s name field immutably for the call."),
        ("cfg>(temporary_2)@L5:arrow:move",
         "len borrows this temporary’s desc field immutably until the call returns.",
         "len borrows this temporary’s desc field immutably for the call."),
    ]);
}

#[test]
fn projected_receiver_two_distinct_results_on_one_line() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/receiver.rs"), &[
        ("cfg>(temporary_3)@L6:arrow:move",
         "len borrows this temporary’s name field immutably until the call returns.",
         "len borrows this temporary’s name field immutably for the call."),
        ("cfg>(temporary_4)@L6:arrow:move",
         "len borrows this temporary’s desc field immutably until the call returns.",
         "len borrows this temporary’s desc field immutably for the call."),
    ]);
}

#[test]
fn projected_receiver_tuple_and_nested_struct() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/field_methods.rs"), &[
        ("joined>(temporary_2)@L6:arrow:move",
         "is_empty borrows field data of the first field of this temporary immutably until the call returns.",
         "is_empty borrows field data of the first field of this temporary immutably for the call."),
        ("joined>(temporary_3)@L7:arrow:move",
         "len borrows the second field of this temporary immutably until the call returns.",
         "len borrows the second field of this temporary immutably for the call."),
    ]);
}

#[test]
fn projected_receiver_two_phase_activation() {
    paired_wording(include_str!("../../scripts/attachment-tests/statics/field_methods.rs"), &[
        ("pair>(temporary_4)@L8:arrow:move",
         "pop borrows this temporary’s data field mutably until the call returns.",
         "pop borrows this temporary’s data field mutably for the call."),
        ("pair>(temporary_5)@L9:arrow:move",
         "remove borrows this temporary’s text field mutably until the call returns.",
         "remove borrows this temporary’s text field mutably for the call."),
    ]);
}

#[test]
fn projected_receiver_field_after_partial_move_examples() {
    paired_wording(include_str!("../../rustviz-plugin/tests/temporary_field_moved_out.rs"), &[
        ("make_q>(temporary_4)@L34:arrow:move",
         "len borrows this temporary’s a field immutably until the call returns.",
         "len borrows this temporary’s a field immutably for the call."),
    ]);
}

#[test]
fn projected_receiver_cannot_end_an_escaping_borrow_at_the_first_return() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "receiver",
        include_str!("../../scripts/attachment-tests/statics/field_limit.rs"), true);
    let doc = Document::parse(&svg).unwrap();
    for mark in ["cfg>(temporary)@L4:arrow:move","cfg>(temporary_2)@L5:arrow:move"] {
        let node=doc.descendants().find(|n|n.attribute("data-rv-id")==Some(mark)).unwrap();
        for attr in [replay::TEXT,replay::BRIEF] {
            let text=node.attribute(attr).unwrap();
            assert!(text.contains("cfg"));
            assert!(!text.contains("until the call returns") && !text.contains("for the call."),
                    "the next call still uses the reference: {text}");
        }
    }
}

#[test]
fn literal_transfer_named_to_scrutinee() {
    paired_wording(include_str!("../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs"), &[
        ("w>(temporary_4)@L33:arrow:move",
         "Move from w to the first field of a temporary tuple.",
         "Move from w to the first field of a temporary tuple."),
        ("w@L33:dot:move",
         "w moves to the first field of a temporary tuple. You can’t use w.",
         "w moved to the first field of a temporary tuple. Unusable."),
        ("(temporary_4)@L33:dot:acquire+branch",
         "This temporary now holds a tuple with 2 fields.",
         "This temporary holds a tuple (2 fields)."),
    ]);
}

#[test]
fn literal_transfer_payload_in_one_arm() {
    // The pattern is (Some(e), _). bb41 tests the discriminant of
    // _51.0. bb44 moves the payload out of that first tuple field.
    paired_wording(include_str!("../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs"), &[
        ("(temporary_4)>e@L34:arrow:move",
         "When Rust matches Some, move from the String in the first field of a temporary tuple to e.",
         "When Rust matches Some, move from the String in the first field of a temporary tuple to e."),
        ("(temporary_4)@L34:dot:move",
         "When Rust matches Some, the String in the first field of this temporary moved out. You can’t use the whole temporary.",
         "When Rust matches Some, the String in the first field of this temporary moved out. You can’t use the whole temporary."),
        ("e@L34:dot:acquire",
         "When Rust matches Some, e receives the value from the String in w.",
         "When Rust matches Some, store the value from the String in w in e."),
    ]);
}

#[test]
fn literal_transfer_call_result_and_tuple_stay_distinct() {
    paired_wording(include_str!("../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs"), &[
        ("(temporary_5)@L33:dot:acquire+move",
         "Field name of make_q’s result moved out. You can’t use the whole temporary.",
         "Field name of make_q’s result moved out. You can’t use the whole temporary."),
        ("(temporary_5)@L33-34:line",
         "This temporary’s name field moved out. You can’t use the whole temporary.",
         "This temporary’s name field moved out."),
        ("(temporary_4)@L33-34:branch_line",
         "This temporary owns its tuple.", "This temporary owns its tuple."),
    ]);
}

#[test]
fn literal_transfer_record_input_and_conditional_binding() {
    paired_wording(include_str!("../../scripts/attachment-tests/products/places.rs"), &[
        ("x>(temporary)@L6:arrow:move",
         "Move from x to field left of a temporary value.", "Move from x to field left of a temporary value."),
        ("(temporary)@L6:dot:acquire",
         "This temporary now owns a Record.", "This temporary owns a new Record."),
        ("(temporary_3)@L10:dot:acquire+move",
         "This moves field right of the result of record into a temporary. If Rust binds c, it gets that value.",
         "Move from field right of the result of record into a temporary. If bound, c gets that value."),
    ]);
}

#[test]
fn literal_transfer_slot_coordinates() {
    paired_wording(include_str!("../../scripts/attachment-tests/products/slots.rs"), &[
        ("b>(temporary)@L6:arrow:move",
         "Move from b to element 1 of a temporary array.", "Move from b to element 1 of a temporary array."),
        ("b@L6:dot:move",
         "b moves to element 1 of a temporary array. You can’t use b.",
         "b moved to element 1 of a temporary array. Unusable."),
        ("y>(temporary_2)@L10:arrow:move",
         "Move from y to the first field of a temporary tuple.", "Move from y to the first field of a temporary tuple."),
        ("(temporary_2)>s@L10:arrow:move",
         "Move from the second field of a temporary tuple to s.", "Move from the second field of a temporary tuple to s."),
    ]);
}

#[test]
fn literal_transfer_whole_call_result_moves_before_the_match() {
    paired_wording(include_str!("../../scripts/attachment-tests/products/arms.rs"), &[
        ("(temporary_2)@L5:dot:acquire+move",
         "This temporary moves to the third field of a temporary tuple. You can’t use this temporary.",
         "This temporary moved to the third field of a temporary tuple. Unusable."),
        ("(temporary)@L8:dot:move",
         "In the (_, _, c) arm, the third field of this temporary moved out. You can’t use the whole temporary.",
         "In the (_, _, c) arm, the third field of this temporary moved out. You can’t use the whole temporary."),
    ]);
}

#[test]
fn literal_transfer_named_update_with_consumed_receiver() {
    paired_wording(include_str!("../../rustviz-plugin/tests/struct_reassign_from_self_1508.rs"), &[
        ("s2@L74:dot:move", "s2 moves to x.a. You can’t use s2.", "s2 moved to x.a. Unusable."),
        ("s3@L81:dot:move", "s3 moves to y.a. You can’t use s3.", "s3 moved to y.a. Unusable."),
        ("s4@L88:dot:move", "s4 moves to z.a. You can’t use s4.", "s4 moved to z.a. Unusable."),
        ("s5@L95:dot:move", "s5 moves to u.0. You can’t use s5.", "s5 moved to u.0. Unusable."),
    ]);
}

#[test]
fn literal_transfer_named_update_on_conditional_path() {
    paired_wording(include_str!("../../rustviz-plugin/tests/edition2024/progen_1906_1127_remaining_01.rs"), &[
        ("s@L11:dot:move",
         "When s.len() > 1 tests false then true, s moves to p.a. You can’t use s.",
         "When s.len() > 1 tests false then true, s moved to p.a. Unusable."),
    ]);
}

#[test]
fn book_interval_assertion_reporter_only_boundaries_stay_internal() {
    // bb0[27] -> bb2[0] goes to assert_failed, not to the next assertion.
    let dir = tempfile::tempdir().unwrap();
    let (svg, proof) = render_with_census(dir.path(), "c15_03_ref_deref", true);
    assert!(!svg.contains("this assert_eq! fails"));
    for kind in ["End", "DirectLimit"] {
        let reporter = |r: &Value| r["witness"]=="Edge(bb0[27], bb2[0])"
            && r["fact"]["kind"]==kind && r["cue"]["AssertFailure"]["mac"]=="assert_eq";
        assert!(proof["internal"].as_array().unwrap().iter().any(reporter));
        assert!(!proof["records"].as_array().unwrap().iter().any(reporter));
    }
    check("c15_03_ref_deref", &[
        ("x@L4:dot:", "The immutable borrow of x ends here.", "The immutable borrow of x ends."),
        ("x@L5:dot:", "The immutable borrow of x created for y ends here.", "The immutable borrow of x created for y ends."),
        ("y@L5:dot:", "This is the last direct use of the reference in y.", "Last direct use of y."),
    ], &["If this assert_eq! fails"]);
}

#[test]
fn book_interval_projected_assertion_ends_keep_the_operands() {
    check("p4_note_anchors", &[
        ("explicit>pair.0@L9:arrow:", "The immutable borrow of pair.0 created for explicit ends here.",
         "The immutable borrow of pair.0 created for explicit ends."),
        ("explicit@L9:dot:", "The immutable borrow of explicit ends here.", "The immutable borrow of explicit ends."),
    ], &["this assert_eq! fails"]);
}

#[test]
fn book_interval_two_distinct_borrows_on_the_same_dot() {
    // _6 = &'?7 (((*_4) as Some).0), _10 = &'?8 _6. Both end on
    // bb8[4] -> bb9[0]. It is the formatting borrow that uses s last.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "c6_05_match_on_ref");
    let a = rows.iter().position(|r|r["phrase"]=="PatternReference").unwrap();
    let (first, last, end) = (&rows[a], &rows[a+1], &rows[a+2]);
    assert_eq!(first["interval"]["loan"]["region"],7);
    assert_eq!(first["interval"]["limit"]["Payload"]["root"]["id"]["local"],1);
    assert_eq!(first["interval"]["issue"],"bb6[1]");
    assert_eq!(last["fact"]["definition"],"bb6[1]");
    assert_eq!(last["witness"],"Point(At(bb6[6]))");
    assert_eq!(last["phrase"]["PatternUse"]["mac"],"println");
    assert_eq!(end["fact"]["loan"]["region"],8);
    assert_eq!(end["fact"]["loan"]["index"],3);
    assert_eq!(end["witness"],"Edge(bb8[4], bb9[0])");
    assert_eq!(end["phrase"],"PatternEnds");
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc,&svg,&rows,&rows),Ok(()));
    for (i,key,bad) in [
        (a, "/interval/from",json!("bb7[12]")),
        (a, "/interval/to",json!("bb17[0]")),
        (a, "/interval/loan/region",json!(8)),
        (a+1, "/fact/holder/id/local",json!(4)),
        (a+1, "/phrase/PatternUse/mac",json!("eprint")),
        (a+1, "/fact/definition",json!("bb2[4]")),
        (a+2, "/fact/loan/index",json!(0)),
        (a+2, "/expansion/effect",json!("bb7[12]")),
    ] {
        let mut altered = rows.clone();
        *altered[i].pointer_mut(key).unwrap()=bad;
        assert_eq!(replay::audit(&doc,&svg,&altered,&altered),
                   Err("different pattern reference or macro return"),"{key}");
    }
}

#[test]
fn book_interval_match_shows_what_is_borrowed_in_order() {
    let holder = "In the Some arm, s holds an immutable reference to the String in opt’s Some variant.";
    let end = "Both borrows end when println! returns.";
    for (fixture,mark) in [
        ("c6_05_match_on_ref","s@L4:dot:"),
        ("iflet_one_line_ref_binding","s@L6:dot:"),
        ("match_arm_macro_ref_binding","s@L9:dot:"),
    ] {
        check(fixture, &[(mark,
            &format!("{holder} println! borrows s immutably for formatting. This is the last direct use of s. {end} s goes out of scope."),
            &format!("{holder} println! borrows s immutably. Last direct use of s. {end} s leaves scope."))],
            &["This reborrow ends when the call in println! returns."]);
    }
}

#[test]
fn book_interval_separate_definitions_sharing_a_name() {
    let first = "In the Some arm, x holds an immutable reference to the String in a’s Some variant. That borrow ends when the call in println! returns.";
    let other = "When matching None then Some, x immutably borrows the String in b’s Some variant until the call in println! returns.";
    check("else_if_let_name_reuse", &[("x@b3_p1@L9:dot:",first,first),("x@b3_p0@L11:dot:",other,other)],
          &["Both borrows end"]);
}

#[test]
fn book_calls_addition_has_one_name() {
    // bb2[3] moves _1 to _4, bb3[2] calls String as Add<&str>
    // with _4 and _5 and writes _3 on return to bb4.
    check("c8_09_string_add", &[
        ("s1>+@L4:arrow:", "Move from s1 to +.", "Move from s1 to +."),
        ("s1@L2-4:line:", "it moves into + on L4.", "the move into + on L4."),
        ("+>s3@L4:arrow:", "s3 gets the result of +.", "s3 gets the result of +."),
        ("s2@L4:dot:", "borrow of s2 ends when the addition finishes.", "borrow of s2 ends after the addition."),
    ], &["into add ", "returned by add.", "to add.", "when add returns."]);
}

#[test]
fn book_calls_right_operand_keeps_conversion_and_reborrow() {
    // _8 = &_2, _7 = &(*_8), _6 = Deref::deref(move _7),
    // _5 = &(*_6). Only _5 is the second argument of Add::add.
    check("c8_09_string_add", &[(
        "s2@L4:call:",
        "Rust borrows s2 immutably, then reborrows it for the conversion. + receives a reborrow of s2’s contents as &amp;str.",
        "Immutable borrow of s2, then reborrow for the conversion. Reborrow of s2’s contents as &amp;str for +.",
    )], &["add reborrows"]);
}

#[test]
fn book_calls_closure_copies_its_input_and_returns_the_sum() {
    // In body 4, bb0[1] copies _2 to _3 and bb0[2] passes _3 to
    // Add::add, returning directly into _0. This is not main's _0.
    check("c13_06_iter_map_collect", &[
        ("x>+@L3:arrow:", "Copy from the immutable reference in x to +.", "Copy from x to +."),
        ("+>caller@L3:arrow:", "The closure returns the result of +.", "The closure returns the result of +."),
        ("x@L3:dot:", "The copy passed to + is the last direct use of x.", "Last direct use of x for +."),
    ], &["call to add","to add.", "add’s result"]);
}

#[test]
fn book_calls_function_and_operator_have_separate_identities() {
    // The source of _0 is an overloaded + in shout, and a normal
    // nested call in the second fixture. Verify both directions.
    check("x14_nested_string_fn", &[
        ("s@b3_p0>+@L2:arrow:", "Move from s to +.", "Move from s to +."),
        ("+>caller@L2:arrow:", "The function returns the result of +.", "The function returns the result of +."),
    ], &["The closure returns", "to add."]);
    check("x13_nested_same_fn_call", &[
        ("add>x@L6:arrow:", "x receives add’s return value, with another add result passed to a in add.",
            "x gets add’s result (pass another add result to a in add)."),
    ], &["result of +.", "to +."]);
}

#[test]
fn book_calls_fresh_binding_then_named_parameter() {
    // bb1[4..=6] _4 = &_1, _3 = &(*_4), notify(move _3).
    // The last direct read in notify itself is bb0[5], _6 = &_1.
    check("c10_05_impl_trait_param", &[
        ("s@L9:call:", "Rust borrows s immutably, then reborrows it for item in notify.",
            "Immutable borrow of s, then reborrow for item in notify."),
        ("item@L4:dot:", "This borrow is the last direct use of item.", "Last direct use of item for this borrow."),
    ], &["reference slot", "notify reborrows &amp;s"]);
}

#[test]
fn book_calls_borrowed_receiver_is_identified_before_the_relay() {
    // get(move _9, move _10) writes _8 at bb4[10]. _9 references
    // scores. _10 comes through _11 from team_name. copied takes _8.
    check("c8_12_hashmap_insert_get", &[
        ("team_name@L7:call:", "Rust borrows team_name immutably, then reborrows it for get.",
            "Immutable borrow of team_name, then reborrow for get."),
        ("scores@L7:call:", "get borrows scores immutably. get’s result goes to copied.",
            "Immutable borrow of scores for get. get’s result goes to copied."),
    ], &["reborrows &amp;team_name", "result for scores goes"]);
}

#[test]
fn book_calls_addition_can_feed_an_aggregate() {
    // Inside Tag::add, bb0[2] moves self.label to _4, bb0[7] borrows
    // other.label, bb1[2] calls Add::add, bb2[2] moves _3 to _0.label.
    check("operator_result_struct_fields", &[
        ("+>caller@L10:arrow:", "The result of + moves to field label of the return value.",
            "Move from the result of + to field label of the return value."),
        ("other.label@L10:call:", "Rust borrows other.label immutably, then reborrows it for the conversion.",
            "Immutable borrow of other.label, then reborrow for the conversion."),
    ], &["returned by add", "add reborrows"]);
    // bb4[2] returns _11, bb5[2] builds Some(move _11).
    check("ctor_not_actor_873", &[("+>o@L21:arrow:", "The result of + moves to the String in o.",
            "Move from the result of + to the String in o.")], &["returned by add"]);
}

#[test]
fn book_calls_addition_replaces_an_existing_string() {
    // bb1[8] returns into _3. bb2[2] drops _2. bb3[0] moves _3 to _2.
    check("operator_result_destination_1351", &[
        ("+>x@b15_p0@L29:arrow:", "The replacement String from + moves to x.",
            "Move from the result of + to x as a replacement."),
        ("x@b15_p0@L29:dot:", "Rust drops the old value in x before replacing it. x now owns the replacement String moved from the result of + (requires mut on x).",
            "Old value in x dropped. x gets the replacement String from + (moved, requires mut on x)."),
    ], &["returned by add", "from add’s result"]);
}

#[test]
fn book_calls_addition_restores_its_moved_operand() {
    // _1 moves before the call. bb4[2] has no surviving runtime
    // destructor for _1. bb5[0] moves the result back to _1.
    check("shapes/v13_s35_concat_reassign_self", &[
        ("+>s1@L6:arrow:", "The String from + moves to s1, reinitializing it.",
            "s1 is initialized again with a move from the result of +."),
        ("s1@L6:dot:", "s1 moves into +. You can’t use s1 until this assignment gives it a new value. s1 owns a String from + again after the move (requires mut on s1). This write runs no destructor for s1.",
            "s1 moved into +. Unusable until this assignment restores it. s1 gets a new String from + (requires mut on s1). No destructor for s1."),
    ], &["into add.", "from add ", "returned by add"]);
}

#[test]
fn book_calls_addition_input_and_result_keep_their_consumers() {
    // bb18[8] produces _23, bb20[2] moves it into Add::add to get _22.
    check("nrfix2_operator_calls", &[("+>joined@L33:arrow:",
        "joined gets the result of +, with String::from’s result moved into +.",
        "joined gets the result of + (move String::from’s result to +).")], &["into add."]);
    // bb0[3] moves _1 to _4, bb0[8] adds, bb1[2] takes _3.
    check("operator_result_destination_1351", &[("s@b18_p7@L39:dot:",
        "The result of + with s moves to s in take.", "Move from the result of + with s to s in take.")],
        &["The add result"]);
}

#[test]
fn book_calls_another_method_can_take_the_sum() {
    // _5 is produced by From::from and _6 reborrows *_7, the
    // Deref::deref result. bb4[2] adds, bb5[2] inserts _4.
    check("rv3_issues/1765_two_phase_multiline_insert", &[
        ("insert>r@L6:arrow:", "r receives insert’s mutable reference, with the result of + moved into insert.",
            "r gets insert’s result (move the result of + to insert)."),
        ("+>@L5:fn:", "The result of String::from moves to +. + reborrows the resulting slice immutably.",
            "Move from String::from’s result to +. Immutable reborrow of the resulting slice for +."),
    ], &["to add.", "add’s result", "add reborrows"]);
}

#[test]
fn vector_loan_single_element_keeps_both_issuances() {
    // bb1[2] _6 = &mut _1, bb1[3] _5 = &mut (*_6). Only _5
    // is moved into the array at bb1[4]. bb2[1] builds slots.
    check("approx_element_ref_689", &[
        ("x@L8:dot:", "The mutable borrow of x starts here (requires mut on x). Element 0 of the new vector holds this reference.",
            "x borrowed (mutable, requires mut on x). Vector element 0 holds this reference."),
        ("slots@L8:dot:", "slots[0] receives a mutable reference to x.", "Store a mutable reference to x in slots[0]."),
    ], &["This provides a mutable reference to x for element", "reference to x supplies element"]);
}

#[test]
fn vector_loan_second_element_is_not_the_first() {
    // bb3[1] borrows a. bb3[4] borrows b, bb3[5] reborrows b.
    // bb23 repeats this with immutable borrows of c and d.
    check("for_ref_holder_1389", &[
        ("a@L9:dot:", "This provides a mutable reference to a for element 0 of the new vector.",
            "a mutable reference to a supplies element 0 of the new vector."),
        ("b@L9:dot:", "Element 1 of the new vector holds this reference.",
            "Vector element 1 holds this reference."),
        ("d@L16:dot:", "Element 1 of the new vector holds this reference.",
            "Vector element 1 holds this reference."),
    ], &["reborrows a mutably for element", "reborrows c immutably for element"]);
}

#[test]
fn vector_loan_repeated_source_has_two_independent_elements() {
    // &one, &*tmp at bb22[2..3] and bb22[6..7]. bb22[8] uses
    // _39 then _41, not the same reference twice.
    check("nrfix2_operator_calls", &[
        ("one@L34:dot:", "Rust reborrows one immutably for element 0 of the new vector. Rust reborrows one immutably for element 1 of the new vector.",
            "Immutable reborrow of one for vector element 0. Immutable reborrow of one for vector element 1."),
    ], &["This provides an immutable reference to one for element"]);
}

#[test]
fn vector_loan_both_steps_on_one_arm() {
    // bb22[2] &_2 then bb22[3] &(*_59), inside the else arm.
    check("assign_branch_holder_1455", &[
        ("b@L28:dot:", "In the else branch, the immutable borrow of b starts here. Element 0 of the new vector holds this reference.",
            "In the else branch, b borrowed (immutable). Vector element 0 holds this reference."),
    ], &["immutable reference to b supplies element 0"]);
}

#[test]
fn vector_loan_projected_input_keeps_the_index_call() {
    // Index::index returns _74 at bb30[5]. bb31[1] _73 = &(*_74),
    // bb31[2] _72 = &(*_73), bb31[3] moves _72 into element zero.
    check("return_nested_place", &[
        ("ps@b33_p2@L79:dot:", "Rust reborrows the target of index’s result immutably for element 0 of the new vector.",
            "Immutable reborrow of the target of index’s result for vector element 0."),
    ], &["immutable reference to the target of index’s result supplies element"]);
}

#[test]
fn vector_loan_fields_keep_both_component_ordinals() {
    // bb5[3..4] &_9 then &(*_15). _14 moves into Holder.r at
    // bb5[5] before the whole Holder moves into the array at bb5[7].
    check("read_through_element_ref", &[("a@L16:dot:",
        "Field r of element 0 of the new vector holds this reference.",
        "Field r of vector element 0 holds this reference.")],
        &["This provides an immutable reference to a for field r of element"]);
    // bb28[3..4] &mut _54 then &mut (*_60). _59 goes into
    // Holder.r at bb28[5] and the Holder enters slot zero at bb28[7].
    check("write_through_element_ref", &[("z@L27:dot:",
        "Field r of element 0 of the new vector holds this reference.",
        "Field r of vector element 0 holds this reference.")],
        &["This provides a mutable reference to z for field r of element"]);
}

#[test]
fn vector_loan_replay_requires_one_exact_reborrow_and_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "approx_element_ref_689");
    let a = rows.iter().position(|r|r["phrase"]=="VectorPosition").unwrap();
    let b = a+1;
    assert_eq!(rows[b]["phrase"],"VectorHolds");
    let start=rows.iter().position(|r|r["mark"]==rows[a]["mark"] && r["fact"]["kind"]=="Borrow").unwrap();
    let doc=Document::parse(&svg).unwrap();
    for (id, key, bad) in [
        (start, "/fact/loan/issue", json!("bb1[3]")),
        (start, "/fact/loan/source/id/local", json!(2)),
        (start, "/fact/loan/kind", json!("Shared")),
        (a, "/explain", json!("Element 1 of the new vector")),
        (b, "/brief", json!("holds a copy.")),
    ] {
        let mut edited=rows.clone();
        *edited[id].pointer_mut(key).unwrap()=bad;
        assert!(replay::audit(&doc,&svg,&edited,&edited).is_err(),"{key}");
    }
    assert_eq!(rows[a]["route"],json!(["bb1[2]","bb1[3]","bb1[4]","bb1[6]","bb2[1]"]));
    assert_eq!(rows[a]["fact"]["delivery"]["reborrow"],"bb1[3]");
    assert_eq!(rows[b]["fact"]["delivery"]["input"],json!({"local":6,"projection":["deref"]}));
    let doc=Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc,&svg,&rows,&rows),Ok(()));
    for (id,key,bad) in [
        (a,"/fact/delivery/reborrow",json!("bb1[2]")),
        (b,"/fact/delivery/definitions/0",json!("bb1[4]")),
        (b,"/fact/delivery/origin/Borrow/kind",json!("Shared")),
        (b,"/fact/delivery/origin/Borrow/source/id/local",json!(2)),
        (a,"/fact/delivery/parcel/Vector/index",json!(1)),
        (b,"/fact/delivery/parcel/Vector/list/array/local",json!(1)),
        (b,"/fact/delivery/input/local",json!(7)),
        (b,"/fact/delivery/input/projection",json!([])),
        (b,"/route/2",json!("bb1[3]")),
    ] {
        let mut edited=rows.clone();
        *edited[id].pointer_mut(key).unwrap()=bad;
        assert_eq!(replay::audit(&doc,&svg,&edited,&edited),
            Err("different vector element or reborrow"),"{key}");
    }
}

#[test]
fn bound_reborrow_keeps_the_original_mutable_borrow() {
    // _8 = &mut _1 at bb5[6], _7 = &(*_8) at [7]. StorageDead(_8)
    // at [10] kills loan 1, not loan 0. Both regions include [11].
    check("rv3_issues/1662_cond_tuple_element_lenders", &[
        ("r@L6:dot:", "r gets an immutable reference by reborrowing &amp;mut a. Rust stops tracking the reborrow separately. The original borrow continues.",
            "r gets an immutable reborrow of &amp;mut a. Tracking of the reborrow ends. The original borrow continues."),
        ("a@L6:dot:", "The mutable borrow of a starts here", "a borrowed (mutable"),
    ], &["r gets a mutable reborrow", "The mutable borrow of a ends here."]);
}

#[test]
fn bound_reborrow_tells_the_two_kinds_apart_on_one_row() {
    // bb2[1..2] writes joined via &mut source, bb3[1..2] via
    // &source. Only the first reborrow is in rustc's BorrowSet.
    check("known_bugs/1662_arm_loan_kinds", &[
        ("joined@L40:dot:", "When flag is true, joined gets an immutable reference by reborrowing &amp;mut source.",
            "When flag is true, joined gets an immutable reborrow of &amp;mut source."),
        ("joined@L40:dot:", "In the else branch, joined gets an immutable reference by reborrowing &amp;source.",
            "In the else branch, joined gets an immutable reborrow of &amp;source."),
        ("left@L49:dot:", "When c is true, left gets an immutable reference by reborrowing &amp;mut n.",
            "When c is true, left gets an immutable reborrow of &amp;mut n."),
    ], &["&amp;amp;source. Rust stops tracking the reborrow"]);
}

#[test]
fn bound_reborrow_shared_parent_has_no_tracked_end() {
    // bb6[2..3] _8 = &_2, _4 = &(*_8). No BorrowIndex for the
    // second Ref, no reason to say that the original borrow ends.
    check("repoint_ref_cond_call_loan_1557", &[
        ("r@L10:dot:", "In the else branch, r gets an immutable reference by reborrowing &amp;b.",
            "In the else branch, r gets an immutable reborrow of &amp;b."),
    ], &["&amp;amp;b. Rust stops tracking the reborrow", "by reborrowing &amp;amp;mut b."]);
}

#[test]
fn bound_reborrow_mutable_receiver_in_one_arm() {
    // _9 = &mut _2, _6 = &mut (*_9) in bb5[1..2]. The original
    // mutable loan survives StorageDead(_9) at bb5[3].
    check("arm_binding_value_1327", &[
        ("r3@L25:dot:", "In the None arm, r3 gets a mutable reference by reborrowing &amp;mut t3.",
            "In the None arm, r3 gets a mutable reborrow of &amp;mut t3."),
    ], &["r3 gets an immutable reborrow of &amp;amp;mut t3."]);
}

#[test]
fn bound_reborrow_storage_kill_and_region_exit_differ() {
    // bb14[7] ends separate tracking of *_41. At bb33[6] → [7]
    // instead, both inferred regions (loans 24,25) end together.
    check("known_bugs/1823_shared_ref_of_mut_siblings", &[
        ("r5@L71:dot:", "by reborrowing &amp;mut a5. Rust stops tracking the reborrow separately. The original borrow continues.",
            "reborrow of &amp;mut a5. Tracking of the reborrow ends. The original borrow continues."),
        ("r17@L151:dot:", "by reborrowing &amp;mut a17. This reborrow ends here.",
            "reborrow of &amp;mut a17. This reborrow ends here."),
    ], &["&amp;amp;mut a17. Rust stops tracking the reborrow"]);
}

#[test]
fn bound_reborrow_replay_ties_both_statements_to_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(),"rv3_issues/1662_cond_tuple_element_lenders");
    let n = rows.iter().position(|r|r["reborrow"]["issue"]=="bb5[7]").unwrap();
    let row = &rows[n]["reborrow"];
    assert_eq!(row["parent"]["index"],0);
    assert_eq!(row["parent"]["region"],8);
    assert_eq!(row["region"],9);
    assert_eq!(row["end"],json!({"from":"bb5[10]","to":"bb5[11]","index":1,"tracking_only":true}));
    let doc=Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc,&svg,&rows,&rows),Ok(()));
    for (key,bad) in [
        ("/issue",json!("bb5[6]")),("/parent/issue",json!("bb6[6]")),
        ("/borrowed/local",json!(1)),("/borrowed/projection",json!([])),
        ("/reference/local",json!(7)),("/reference/projection",json!(["deref"])),
        ("/holder/id/local",json!(1)),("/parent/kind",json!("Shared")),
        ("/region",json!(8)),("/kind",json!("Mutable")),("/end/index",json!(0)),
        ("/end/to",json!("bb5[12]")),("/end/from",json!("bb5[9]")),
        ("/end/tracking_only",Value::Null),
    ] {
        let mut edited=rows.clone();
        *edited[n]["reborrow"].pointer_mut(key).unwrap()=bad;
        assert_eq!(replay::audit(&doc,&svg,&edited,&edited),Err("different bound reborrow"),"{key}");
    }
}

#[test]
fn sentence_case_temporary_in_a_restriction() {
    // Body 4. The result of String::from at bb1[2] is _5.
    // bb2[0] takes an immutable reference to it for Some at bb2[1].
    check("extended_temp_block_branch_1383", &[
        ("(temporary)@b4_p1@L14-15:line:",
            "While the immutable borrow of this temporary lasts, you can’t move this temporary, change it or borrow it mutably.",
            "During this temporary’s immutable borrow, you can’t move this temporary, change it or borrow it mutably."),
        ("(temporary)@b4_p1@L14:dot:",
            "When c is true, the immutable borrow of String::from’s result starts here.",
            "When c is true, String::from’s result borrowed (immutable)."),
    ], &["of This temporary", "move This temporary", "During This temporary"]);
}

#[test]
fn sentence_case_move_after_a_condition() {
    // Body 18. _8 = copy _1 (c) at bb7[2]. The nonzero edge runs
    // bb8[1] _10 = move _4.0 (q.name), then _2.0 gets _10 at bb8[4].
    check("break_field_out_1280", &[
        ("r@b18_p6.0@L70:dot:", "When c is true, the value for r.0 comes from moving q.name.",
            "When c is true, move q.name for r.0."),
    ], &[", The value for "]);
}

#[test]
fn competing_loan_ends_before_pointer_comparison() {
    // Body 4. Loan 5 in the argument to local_view at bb16[12]
    // ends at the raw address of *middle, not at the end of iter.
    // Loan 6 feeds Index at bb19[13] and ends at the second address.
    let dir=tempfile::tempdir().unwrap();
    let (_,records)=render(dir.path(),"rv3_v2_iterator_contents");
    let ends=records.iter().filter(|r|
        r["mark"]=="values@L12:dot:static_reacquire+static_lend+branch"
        && r["fact"]["kind"]=="End").collect::<Vec<_>>();
    assert_eq!(ends.len(),2);
    for (k,at,exit,route,which) in [
        (5,"bb16[12]","Edge(bb19[7], bb19[8])",json!(["bb16[12]","bb16[13]","bb16[14]"]),"from L11"),
        (6,"bb19[12]","Edge(bb20[2], bb20[3])",json!(["bb19[12]","bb19[13]"]),"for values[1]"),
    ] {
        let p=ends.iter().find(|p|p["fact"]["loan"]["index"]==k).unwrap();
        assert_eq!(p["fact"]["loan"]["issue"],at);
        assert_eq!(p["witness"],exit);
        assert_eq!(p["end_origin"]["route"],route);
        assert_eq!(p["explain"],format!("The immutable borrow of values {which} ends here."));
        assert_eq!(p["brief"],format!("The immutable borrow of values {which} ends."));
    }
}

#[test]
fn competing_loan_ends_through_distinct_parameters() {
    // Two &s, followed by shared reborrows into _18 and _20.
    // longest consumes those locals in slots 1 and 2 at bb13[11].
    let dir=tempfile::tempdir().unwrap();
    let (_,records)=render(dir.path(),"geometry_1907/rv3_1907_1127_35_arrow_along_leg");
    for (k,issue,parameter,argument) in [(4,"bb13[5]","a",1),(5,"bb13[9]","b",2)] {
        let p=records.iter().find(|p|p["mark"]=="s@b6_p1@L15:dot:static_lend+static_reacquire"
            && p["fact"]["kind"]=="End" && p["fact"]["loan"]["index"]==k).unwrap();
        assert_eq!(p["witness"],"Edge(bb14[2], bb14[3])");
        assert_eq!(p["end_origin"]["issue"],issue);
        assert_eq!(p["end_origin"]["argument"],argument);
        assert_eq!(p["explain"],format!("The immutable borrow of s for {parameter} in longest ends here."));
        assert_eq!(p["brief"],format!("The immutable borrow of s for {parameter} in longest ends."));
    }
}

#[test]
fn competing_loan_ends_on_the_two_legs_of_a_chain() {
    // The two Deref inputs at bb16[4] and bb22[5] feed first and
    // last. The loan ends on None or at the read of the Some field.
    let dir=tempfile::tempdir().unwrap();
    let (_,records)=render(dir.path(),"known_bugs/1686_nested_chain");
    for (k,issue,method,none,some) in [
        (4,"bb16[4]","first","Edge(bb18[3], bb31[0])","Edge(bb20[1], bb20[2])"),
        (6,"bb22[5]","last","Edge(bb24[3], bb28[0])","Edge(bb26[1], bb26[2])"),
    ] {
        for (mark,exit) in [
            ("v@L7:dot:static_reacquire",none),
            ("v@L7:dot:static_reacquire+static_lend",some)
        ] {
            let p=records.iter().find(|p|p["mark"]==mark && p["fact"]["kind"]=="End"
                && p["fact"]["loan"]["index"]==k).unwrap();
            assert_eq!(p["witness"],exit);
            assert_eq!(p["end_origin"]["issue"],issue);
            let variant=if exit==none{"None"}else{"Some"};
            assert_eq!(p["end_origin"]["outcome"]["choice"],variant);
            assert_eq!(p["explain"],format!("When {method} returns {variant}, the immutable borrow of v ends here."));
            assert_eq!(p["brief"],format!("When {method} returns {variant}, the immutable borrow of v ends."));
        }
    }
}

#[test]
fn competing_loan_ends_after_an_earlier_loop() {
    // Both None edges are on L8. Only the iter_mut loan can end at
    // the exhaustion of the for loop on L5.
    let dir=tempfile::tempdir().unwrap();
    let (_,side)=render_source(dir.path(),"chain",r#"fn inspect(mut v: Vec<String>, mut s: String, stop: bool) {
    'outer: {
        for item in v.iter_mut() {
            if stop { break; }
        }
        if s.len() > 1 { break 'outer; }
        s = s.clone();
        if let Some(x) = v.first() && s.len() > 1 && let Some(y) = v.last() {
            drop(s);
        } else {
            drop(s);
        }
    }
}
"#,false);
    let rows=side["records"].as_array().unwrap();
    for (k,issue,method,none) in [
        (6,"bb20[5]","first","Edge(bb22[3], bb35[0])"),
        (8,"bb26[5]","last","Edge(bb28[3], bb32[0])")
    ] {
        let p=rows.iter().find(|p|p["fact"]["kind"]=="End" && p["witness"]==none).unwrap();
        assert_eq!(p["fact"]["loan"]["index"],k);
        assert_eq!(p["fact"]["loan"]["issue"],issue);
        assert_eq!(p["mark"],"v@L8:dot:static_lend+branch");
        for key in ["explain","brief"] {
            assert!(p[key].as_str().unwrap().starts_with(&format!("When {method} returns None, the immutable borrow of v ends")));
        }
    }
    let early=rows.iter().filter(|p|p["mark"].as_str().unwrap().starts_with("v@L5:dot:")
        && p["fact"]["kind"]=="End").collect::<Vec<_>>();
    assert_eq!(early.len(),1);
    assert_eq!(early[0]["witness"],"Edge(bb8[0], bb10[0])");
}

#[test]
fn competing_loan_ends_of_a_guard_belong_to_its_own_arm() {
    // bb7[1] borrows pair.0.Some.0 for a. Both the failure edge and
    // the last read on success belong to the second guard.
    let dir=tempfile::tempdir().unwrap();
    let (svg,side)=render_source(dir.path(),"guard",r#"fn pick_nonempty(pair: (Option<Box<String>>, Option<Box<String>>)) -> Option<Box<String>> {
    match pair {
        (Some(b), None) | (None, Some(b)) if !b.is_empty() => Some(b),
        (Some(a), Some(_)) if !a.is_empty() => Some(a),
        _ => None,
    }
}
"#,false);
    let rows=side["records"].as_array().unwrap();
    for edge in ["Edge(bb19[0], bb20[0])","Edge(bb21[4], bb21[5])"] {
        let p=rows.iter().find(|p|p["fact"]["kind"]=="End" && p["witness"]==edge
            && p["fact"]["loan"]["index"]==0).unwrap();
        assert_eq!(p["fact"]["loan"]["issue"],"bb7[1]");
        assert_eq!(p["mark"],"pair.0@L4:dot:static_reacquire+move");
    }
    let doc=Document::parse(&svg).unwrap();
    for (line,field,binding) in [(3,0,"b"),(3,1,"b"),(4,0,"a")] {
        let id=format!("pair.{field}@L{line}:dot:");
        let m=doc.descendants().find(|n|n.attribute("data-rv-id").is_some_and(|s|s.starts_with(&id))).unwrap();
        for (key,how) in [(replay::TEXT,"ends here"),(replay::BRIEF,"ends")] {
            let words=m.attribute(key).unwrap();
            let which=format!("The guard’s immutable borrow of the Some part of pair.{field} for {binding} {how} on both paths.");
            assert!(words.contains(&which),"{words}");
        }
    }
    let first=rows.iter().position(|p|p["phrase"]["GuardLoan"]["binding"]=="a").unwrap();
    let next=rows.iter().position(|p|p["phrase"]=="GuardExits" && p["node"]==rows[first]["node"]).unwrap();
    for (i,k,bad) in [
        (first,"/phrase/GuardLoan/binding",json!("b")),
        (next,"/fact/loan/index",json!(6)),
        (next,"/arm",rows[first]["arm"].clone()),
        (next,"/witness",rows[first]["witness"].clone()),
    ] {
        let mut altered=rows.clone();
        *altered[i].pointer_mut(k).unwrap()=bad;
        assert_eq!(replay::audit(&doc,&svg,&altered,&altered),Err("different guard loan or exits"),"{k}");
    }
}

#[test]
fn competing_loan_ends_on_entry_to_a_second_test() {
    let dir=tempfile::tempdir().unwrap();
    let (_,side)=render_source(dir.path(),"twice",r#"fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
fn f(s: String, o: Option<String>) {
    match o {
        Some(ref x) if x.len() > 1 => (),
        Some(_) => {
            let r = longest(&s, &s);
            if s.len() > 1 {
                let c = || r.len();
                let moved = s;
            } else if s.len() > 1 {
                let moved = || drop(s);
            } else {
                let r3 = &s;
                println!("{}", r3);
            }
        }
        None => (),
    }
}
"#,false);
    let rows=side["records"].as_array().unwrap();
    // bb11[2] tests the first comparison. bb14[5] calls len
    // again on the false leg. This second borrow is unrelated.
    let mut refs=vec![];
    for p in rows.iter().filter(|p|p["fact"]["kind"]=="End" && p["witness"]=="Edge(bb11[2], bb14[0])") {
        assert!(p["mark"].as_str().unwrap().starts_with("s@L12:dot"));
        assert_eq!(p["end_origin"]["comparison"],json!(["s.len() > 1",9,false]));
        let name=p["end_origin"]["origin"]["Parameter"]["name"].as_str().unwrap();
        let text=format!("When (s.len() > 1) on L9 is false, the immutable borrow of s for {name} in longest ends");
        assert_eq!(p["explain"],format!("{text} here."));
        assert_eq!(p["brief"],format!("{text}."));
        refs.push(name);
    }
    refs.sort_unstable();
    assert_eq!(refs,["a","b"]);
    assert!(rows.iter().any(|p|p["fact"]["kind"]=="End" && p["witness"]=="Edge(bb14[5], bb15[0])" &&
        p["explain"].as_str().unwrap().ends_with("immutable borrow of s ends when len returns.") && p["end_origin"].is_null()));
}

#[test]
fn overwrite_order_in_a_repeated_tuple_destination() {
    // bb0[10] moves a into the RHS. The empty bb5[3] drop
    // disappears. bb8[3] actually drops the b installed in bb6[0].
    let dir=tempfile::tempdir().unwrap();
    let (svg,rows)=render(dir.path(),"edition2024/assignment_review_p4");
    let doc=Document::parse(&svg).unwrap();
    let mark="a@L14:dot:move+acquire";
    let pick=|key:&str|rows.iter().position(|r|r["mark"]==mark && r["witness"]==key
        && matches!(r["fact"]["kind"].as_str(),Some("Consumed"|"Store"|"Drop"))).unwrap();
    let first=pick("Point(At(bb6[0]))");
    let old=pick("Point(At(bb8[3]))");
    let next=pick("Point(At(bb9[0]))");
    assert!(pick("Point(At(bb0[10]))")<first && first<old && old<next);
    assert_eq!(rows[first]["refill"][0],"bb5[3]");
    assert_eq!(rows[old]["overwrite"],rows[next]["overwrite"]);
    assert_eq!(rows[old]["overwrite"]["earlier"],json!(["bb0[10]","bb6[0]"]));
    let dot=doc.descendants().find(|n|n.attribute("data-rv-id")==Some(mark)).unwrap();
    assert!(dot.attribute(replay::TEXT).unwrap().contains(
        "After the first reassignment, a holds a Token. This write runs no destructor for a. a receives the value moved from b. Before the second reassignment, Rust drops the old value in a. After the second reassignment, a holds a Token. a receives the value moved from c."));
    assert!(dot.attribute(replay::BRIEF).unwrap().contains(
        "After the first reassignment, a holds a Token. No destructor for a. Store the value moved from b in a. Before the second reassignment, old value in a dropped. After the second reassignment, a holds a Token. Store the value moved from c in a."));
    for (i,pointer,bad) in [
        (first,"/reassignment",json!(2)),(first,"/refill/0",json!("bb8[3]")),
        (old,"/overwrite/earlier",json!(["bb0[10]"])),(old,"/overwrite/base/local",json!(2)),
        (next,"/overwrite/store",json!("bb6[0]"))] {
        let mut altered=rows.clone();
        *altered[i].pointer_mut(pointer).unwrap()=bad;
        assert_eq!(replay::audit(&doc,&svg,&altered,&altered),Err("different replacement order"));
    }
}

#[test]
fn overwrite_order_before_a_field_gets_a_different_borrow() {
    // (_4.0: H) changes from borrowing old to borrowing new.
    // Only the region variables of the two projection types differ.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"known_bugs/1677_drop_holder_rhs");
    let a=rows.iter().filter(|r|r["mark"]=="p.h@L87:dot:owner_drop_at_reassign+acquire").collect::<Vec<_>>();
    assert_eq!(a.len(),2);
    assert_eq!(a[0]["witness"],"Point(At(bb6[1]))");
    assert_eq!(a[1]["witness"],"Point(At(bb7[0]))");
    assert_eq!(a[0]["overwrite"]["base"],json!({"local":4,"projection":[{"field":0}]}));
    assert_eq!(a[0]["overwrite"],a[1]["overwrite"]);
    assert_eq!(a[0]["explain"],"Rust drops the old value in p.h before replacing it.");
    assert_eq!(a[0]["brief"],"Old value in p.h dropped.");
    assert_eq!(a[1]["explain"],"p.h now holds the new H.");
    assert_eq!(a[1]["brief"],"p.h holds the new H.");
}

#[test]
fn overwrite_order_through_two_dereferences_after_a_return() {
    // True returns. On false, retained drop of **_2 via *_28
    // in bb6 executes before **_2 gets String::new's result.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"rv3_issues/1735_deref_deref_write");
    let a=rows.iter().filter(|r|r["mark"]=="b@L7:dot:acquire+owner_drop_at_reassign").collect::<Vec<_>>();
    assert_eq!(a[0]["witness"],"Point(At(bb6[0]))");
    assert_eq!(a[1]["witness"],"Point(At(bb7[0]))");
    assert_eq!(a[0]["overwrite"]["base"],json!({"local":2,"projection":["deref","deref"]}));
    assert_eq!(a[0]["explain"],"When c is false, Rust drops the old value in **b before replacing it.");
    assert_eq!(a[0]["brief"],"When c is false, old value in **b dropped.");
    assert_eq!(a[1]["explain"],"When c is false, this assignment writes a new value to **b.");
    assert_eq!(a[1]["brief"],"When c is false, **b is written here.");
}

#[test]
fn overwrite_order_only_the_old_box_is_destroyed() {
    // The pointee moved into drop(*b) on L19. The allocation
    // still needs Box::drop at bb5 before the next Box at bb6.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"p4_box_join");
    let a=rows.iter().filter(|r|r["mark"]=="b@b4_p1@L20:dot:owner_drop_at_reassign+acquire").collect::<Vec<_>>();
    assert_eq!(a[0]["witness"],"Point(At(bb5[1]))");
    assert_eq!(a[0]["fact"]["decision"],"BoxDestructor");
    assert_eq!(a[0]["explain"],"Rust runs the Box destructor for the old value in b.");
    assert_eq!(a[0]["brief"],"Box destructor for the old value in b runs.");
    assert_eq!(a[1]["witness"],"Point(At(bb6[0]))");
    assert!(a.iter().all(|r|r["fact"]["decision"]!="Pointee"));
}

#[test]
fn overwrite_order_identical_rhs_calls_keep_their_distinct_writes() {
    // The initial make() is not a reassignment. Four subsequent
    // calls each return before their own retained drop and store.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"rv3_issues/1723_five_calls_one_line");
    let a=rows.iter().filter(|r|r["mark"]=="s@L3:dot:acquire").collect::<Vec<_>>();
    assert_eq!(a.len(),9);
    assert!(a[0]["reassignment"].is_null());
    for (i,label) in ["first","second","third","fourth"].iter().enumerate() {
        let (old,new)=(a[2*i+1],a[2*i+2]);
        assert_eq!(old["witness"],format!("Point(At(bb{}[0]))",4*i+2));
        assert_eq!(new["witness"],format!("Point(At(bb{}[0]))",4*i+3));
        for style in ["explain","brief"] {
            assert!(old[style].as_str().unwrap().starts_with(&format!("Before the {label} reassignment, ")));
            assert!(new[style].as_str().unwrap().starts_with(&format!("After the {label} reassignment, ")));
            assert!(new[style].as_str().unwrap().contains("make"));
        }
    }
}

#[test]
fn overwrite_order_write_certified_on_its_outgoing_edge() {
    // The drop of (*_3).0 ends bb0. The field assignment is
    // the first statement of bb1. Its effect is on 0 -> 1.
    let dir=tempfile::tempdir().unwrap();
    let (_,rows)=render(dir.path(),"edition2024/assignment_review_p4");
    let a=rows.iter().filter(|r|r["mark"]=="place.member@L93:dot:acquire+owner_drop_at_reassign").collect::<Vec<_>>();
    assert_eq!(a[0]["witness"],"Point(At(bb0[5]))");
    assert_eq!(a[1]["witness"],"Edge(bb1[0], bb1[1])");
    assert_eq!(a[0]["overwrite"]["base"],json!({"local":3,"projection":["deref",{"field":0}]}));
    assert_eq!(a[1]["overwrite"],a[0]["overwrite"]);
    assert_eq!(a[0]["brief"],"Old value in place.member dropped.");
    assert_eq!(a[1]["brief"],"place.member is written here.");
    assert_eq!(a[2]["brief"],"Store the value moved from incoming in place.member.");
}

#[test]
fn component_certainty_boxed_fields_change_within_one_arm() {
    // Two distinct MoveOuts on the true path. The false edge from
    // bb5 goes directly to bb9, then both paths reach bb10.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_owner_lines_1852");
    check_field_gap(&svg, "b@b9_p0@L26-27:branch_line:", "23.0",
        "b.0 was moved out, so you can’t use b as a whole. You can still read b.1.",
        "b.0 moved out. b.1 still usable.");
    check_field_gap(&svg, "b@b9_p0@L27-28:branch_line:", "23.0",
        "b.0 and b.1 were moved out. You can’t use b as a whole.",
        "b.0 and b.1 moved out. No whole use of b.");
    check_field_gap(&svg, "b@b9_p0@L28-30:line:", "",
        "b.0 and b.1 may have been moved out. You can’t use b as a whole.",
        "b.0 and b.1 may have been moved out. No whole use of b.");
}

#[test]
fn component_certainty_payload_and_allocation_are_distinct() {
    // (s, 0) consumes just the String. The x pattern in the
    // adjacent arm moves *b1. Neither takes the allocation.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "box_payload_whole_move_898");
    check_field_gap(&svg, "b1@L12-13:branch_line:", "18.0",
        "b1.0 was moved out. You can’t read b1, but it still owns its allocation. You can still read b1.1.",
        "b1.0 moved out. No whole use. Allocation still owned. b1.1 still usable.");
    for (id, leg, name) in [("b1@L13-14:", "18.1", "b1"), ("b2@L19-20:", "127.1", "b2")] {
        check_field_gap(&svg, id, leg,
            &format!("The contents of {name} were moved out. You can’t read {name}, but it still owns its allocation."),
            &format!("Contents were moved out of {name}. No whole use. Allocation still owned."));
    }
}

#[test]
fn component_certainty_fixed_array_before_the_test() {
    // [x,y] is irrefutable. Both moves precede the short circuit
    // on c. Borrowing either r or r.pair after L13 gives E0382.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1711_struct_inner_move_chain");
    for parent in ["r", "r.pair"] {
        for interval in ["13-15", "15-16"] {
            check_field_gap(&svg, &format!("{parent}@L{interval}:line:"), "",
                &format!("r.pair[0] and r.pair[1] were moved out. You can’t use {parent} as a whole."),
                &format!("r.pair[0] and r.pair[1] moved out. No whole use of {parent}."));
        }
    }
}

#[test]
fn component_certainty_moves_before_and_after_a_box_take() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1711_struct_inner_moves");
    check_field_gap(&svg, "p@b9_p1@L13-14:", "6.0",
        "p.a[0] was moved out, so you can’t use p as a whole. You can still read p.q and p.z.",
        "p.a[0] moved out. p.q and p.z still usable.");
    for interval in ["14-15", "15-16"] {
        check_field_gap(&svg, &format!("p@b9_p1@L{interval}:"), "6.0",
            "p.a[0] and *p.q were moved out. You can’t use p as a whole. You can still read p.z.",
            "p.a[0] and *p.q moved out. No whole use of p. p.z still usable.");
    }
    check_field_gap(&svg, "p@b9_p1@L16-17:line:", "",
        "p.a[0] and *p.q may have been moved out.", "p.a[0] and *p.q may have been moved out.");
}

#[test]
fn component_certainty_final_let_before_unit() {
    // bb1[4] takes ap.xs[0]. StorageDead(n) is on the binding
    // token, followed by the block's implicit () in bb2[2].
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1595_struct_arm_parts_moved");
    check_field_gap(&svg, "ap@L194-195:line:", "",
        "ap.a and ap.xs[0] were moved out. You can’t use ap as a whole. You can still read ap.tag.",
        "ap.a and ap.xs[0] moved out. No whole use of ap. ap.tag still usable.");
}

#[test]
fn component_certainty_before_a_conditional_refill() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "scope_drop_review");
    check_field_gap(&svg, "a@b7_p0@L13-15:", "10.0",
        "a[0] was moved out. You can’t use a as a whole until a[0] is definitely initialized again.",
        "a[0] moved out. Reading all of a requires reinitializing a[0].");
}

#[test]
fn component_certainty_exclusive_bindings_and_intact_path() {
    // bb10 and bb11 assign the same x from different Some payloads.
    // The else leg reaches bb20 without consuming either.
    let d = tempfile::tempdir().unwrap();
    let (svg, rows) = render(d.path(), "or_pattern_if_let_different_values_else");
    check_field_gap(&svg, "t@L3-5:branch_line:full_privilege_uninit", "24.0",
        "Either the String in t.0 or the String in t.1 was moved out.",
        "Either the String in t.0 or the String in t.1 moved out.");
    let arm = rows.iter().find(|r| r["one_moved"] == true && r["fact"]["kind"]=="Access").unwrap();
    assert_eq!(arm["exclusive_moves"].as_array().unwrap().len(), 2);
    assert_eq!(arm["exclusive_moves"][0][0]["id"]["projection"],
        json!([{"field":0},{"downcast":1},{"field":0}]));
    check_field_gap(&svg, "t@L5-7:branch_line:", "24.1", "t holds a value here.", "t holds a value.");
    check_field_gap(&svg, "t@L7-8:line:", "",
        "The String in t.0 or the String in t.1 may have been moved out.",
        "Possible move of the String in t.0 or the String in t.1.");
}

#[test]
fn component_certainty_nested_alternatives_keep_the_sibling() {
    // Either Some payload can move on entry. Neither choice touches the
    // Copy sibling t.0, even though a read of the whole tuple is rejected.
    let src = include_str!("../../rustviz-plugin/tests/or_pattern_nested_if_let.rs");
    brief_conditions::edit(src, "println!", "let _ = &t; println!", Some("E0382"));
    brief_conditions::edit(src, "println!", "let _ = &t.0; println!", None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "or_pattern_nested_if_let");
    let key = "t@L3-5:branch_line:full_privilege";
    let doc = Document::parse(&svg).unwrap();
    for suffix in ["", "#2", "#3"] {
        let id = format!("{key}{suffix}");
        let center = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id.as_str())).unwrap();
        assert_eq!(center.attribute("data-rv-state"), Some("full_privilege"));
        for side in ["/side1", "/side2"] {
            let name = format!("{id}{side}");
            let rail = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(name.as_str())).unwrap();
            assert_eq!(rail.attribute("data-rv-state"), Some("full_privilege"));
            assert_eq!(rail.attribute("data-rv-leg"), Some("26.0"));
            assert_eq!(rail.attribute("data-hash"), center.attribute("data-hash"));
            assert!(rail.attribute("class").unwrap().contains("hollow"));
            assert!(rail.attribute("style").unwrap().contains("stroke-dasharray: none"));
        }
    }
    check_field_gap(&svg, key, "26.0",
        "Either the String in t.1.0 or the String in t.1.1 was moved out. You can’t use t as a whole. You can still read t.0.",
        "Either the String in t.1.0 or the String in t.1.1 moved out. No whole use of t. t.0 still usable.");
}

#[test]
fn component_certainty_labeled_break_skips_the_refill() {
    // *b moves at bb2[4]. bb7[4] branches to bb14 without the write at bb11[0].
    let d = tempfile::tempdir().unwrap();
    let (svg, rows) = render(d.path(), "edition2024/progen_1906_2711_remaining_05");
    let id = "b@L10-12:branch_line:full_privilege_uninit";
    check_field_gap(&svg, id, "",
        "When r.is_empty() is true, the contents of b were moved out.",
        "When r.is_empty() is true, contents were moved out of b.");
    assert!(rows.iter().any(|r| r["mark"] == id && r["witness"] == "Point(Before(bb7[4]))"));
}

#[test]
fn component_certainty_labeled_tail_takes_the_contents() {
    // Only the fallthrough edge takes *b. The break returns a fresh String.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "tail", r#"fn run(b: Box<String>) {
    let s = 'blk: {
        if b.len() > 2 { break 'blk String::from("rust"); }
        *b
    };
}
"#, false);
    check_field_gap(&svg, "b@L4-5:line:", "",
        "When (b.len() &gt; 2) is false, the contents of b were moved out.",
        "When (b.len() &gt; 2) is false, contents were moved out of b.");
}

#[test]
fn component_certainty_guarded_boxed_variants() {
    // The guard tests a reference. Only a successful test moves the Text field.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "packet", r#"enum Message { Text(String), Pair(String, String) }
fn run(packet: Box<Message>) {
    match *packet {
        Message::Text(item) if !item.is_empty() => drop(item),
        Message::Pair(item, _) => drop(item),
        _ => (),
    }
}
"#, false);
    for (interval, leg, field) in [
        ("4-5", "4.0", "Text part of *packet"),
        ("5-6", "4.1", "first field of Pair(…) in *packet"),
    ] {
        check_field_gap(&svg, &format!("packet@L{interval}:branch_line:"), leg,
            &format!("The {field} was moved out, so you can’t use packet as a whole."),
            &format!("The {field} moved out. No whole use of packet."));
    }
    check_field_gap(&svg, "packet@L7-8:line:", "",
        "The Text part of *packet or the first field of Pair(…) in *packet may have been moved out.",
        "Possible move of the Text part of *packet or the first field of Pair(…) in *packet.");
}

#[test]
fn component_certainty_boxed_tail_after_arm_drop() {
    // Each binding moves *b. Dropping the binding at the closing brace never refills b.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "slice", r#"fn run(v: Vec<String>, b: Box<String>) {
    if let Some(_) = v.last() {
        match &v[..] {
            [] => {}
            [x] => {
                let s = *b;
            }
            [x, rest @ ..] => {
                let t = *b;
            }
        }
    }
}
"#, false);
    for (interval, leg) in [("6-7", "6.0/16.1"), ("9-10", "6.0/16.2")] {
        check_field_gap(&svg, &format!("b@L{interval}:branch_line:"), leg,
            "The contents of b were moved out. You can’t read b, but it still owns its allocation.",
            "Contents were moved out of b. No whole use. Allocation still owned.");
    }
    check_field_gap(&svg, "b@L7-8:branch_line:", "6.0/16.0",
        "In the [] arm, b owns its Box.", "In the [] arm, b owns its Box.");
}

#[test]
fn component_certainty_first_let_in_chain() {
    // Both patterns initialize x. Neither move depends on the later test of b.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "chain", r#"fn combine(a: (Option<String>, Option<String>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        x.len() + y.len()
    } else {
        b.map_or(0, |s| s.len())
    }
}
"#, false);
    check_field_gap(&svg, "a@L2-4:branch_line:full_privilege_uninit", "6.0",
        "Either the String in a.0 or the String in a.1 was moved out.",
        "Either the String in a.0 or the String in a.1 moved out.");
}

#[test]
fn component_certainty_guarded_array_and_join() {
    // The guard borrows both. Its success moves 0 and 1, its failure
    // moves just 1 in the second arm. Both paths reach the drop of arr.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "guard", r#"fn pick(arr: [String; 2]) -> String {
    match arr {
        [a, b] if a.len() > b.len() => a,
        [_, b] => b,
    }
}
"#, false);
    check_field_gap(&svg, "arr@L3-4:branch_line:", "4.0",
        "arr[0] and arr[1] were moved out. You can’t use arr as a whole.",
        "arr[0] and arr[1] moved out. No whole use of arr.");
    check_field_gap(&svg, "arr@L4-5:branch_line:", "4.1",
        "arr[1] was moved out, so you can’t use arr as a whole.",
        "arr[1] moved out. No whole use of arr.");
    check_field_gap(&svg, "arr@L5-6:line:", "",
        "arr[1] was moved out. arr[0] may have been moved out.",
        "arr[1] moved out. Possible move of arr[0].");
}

#[test]
fn component_certainty_array_alternative_and_join() {
    // Two possible MoveOuts feed the first binding and exactly one
    // executes. At the join the last arm took neither String.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "slots", r#"fn take(arr: [Option<String>; 2]) -> Option<String> {
    match arr {
        [Some(s), None] | [None, Some(s)] => Some(s),
        [Some(a), Some(_)] => Some(a),
        [None, None] => None,
    }
}
"#, false);
    check_field_gap(&svg, "arr@L3-4:branch_line:full_privilege_uninit", "4.0",
        "Either the String in arr[0] or the String in arr[1] was moved out.",
        "Either the String in arr[0] or the String in arr[1] moved out.");
    check_field_gap(&svg, "arr@L4-5:branch_line:", "4.1",
        "The String in arr[0] was moved out, so you can’t use arr as a whole.",
        "The String in arr[0] moved out. No whole use of arr.");
    check_field_gap(&svg, "arr@L6-7:line:", "",
        "The String in arr[0] or the String in arr[1] may have been moved out.",
        "Possible move of the String in arr[0] or the String in arr[1].");
}

#[test]
fn component_certainty_keep_unrelated_arm_caption() {
    // Here the two sides of the bend are on the same arm, but no
    // pattern on the opposite arm selects one of two components.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "alias_d_tie");
    let doc = Document::parse(&svg).unwrap();
    for part in ["bevel1", "bevel2"] {
        let id = format!("s@L14-15:branch_line:full_privilege/{part}");
        let n = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(&id)).unwrap();
        for attr in [replay::TEXT, replay::BRIEF] {
            assert_eq!(n.attribute(attr), Some("This line tracks s in the if branch."));
        }
    }
}

// Both legs must survive as distinct proofs even when one sentence
// suffices for the reader. Check the physical tooltip in both styles.
fn paired_exit(fixture: &str, mark: &str, name: &str, drop: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), fixture);
    paired_exit_in(&svg, &rows, mark, name, drop);
}
fn paired_exit_in(svg: &str, rows: &[Value], mark: &str, name: &str, drop: bool) {
    let doc = Document::parse(svg).unwrap();
    let node = doc.descendants().find(|n|
        n.attribute("data-rv-id").is_some_and(|x| x.starts_with(mark))).unwrap();
    let ending = format!("{name} goes out of scope on both paths.");
    for (key, tail) in [(replay::TEXT, " Its resource is dropped."), (replay::BRIEF, " Resource dropped.")] {
        let actual = node.attribute(key).unwrap();
        assert_eq!(actual.matches(&ending).count(), 1, "{actual}");
        assert_eq!(actual.contains(&(ending.clone() + tail)), drop, "{actual}");
        assert!(!actual.contains(&format!("On this path, {name} goes out of scope.")));
    }
    let ends: Vec<_> = rows.iter().enumerate().filter(|(_, r)|
        r["mark"] == node.attribute("data-rv-id").unwrap() &&
        matches!(r["phrase"].as_str(), Some("EitherScope" | "EitherOutcome"))).collect();
    let &[(i, first), (j, last)] = ends.as_slice() else { panic!("missing pair on {mark}") };
    assert_eq!(first["fact"]["place"], last["fact"]["place"]);
    assert_eq!(first["fact"]["kind"], if drop { "Drop" } else { "StorageEnd" });
    assert_ne!(first["arm"], last["arm"]);
    assert_ne!(first["witness"], last["witness"]);
    for (id, path, bad) in [
        (j, "/arm", first["arm"].clone()),
        (i, "/witness", last["witness"].clone()),
        (j, "/fact/place/id/local", json!(0)),
        (j, "/phrase", json!("EitherScope")),
        (j, if drop { "/fact/flag" } else { "/fact/initialized" }, json!(drop)),
    ] {
        let mut altered = rows.to_vec();
        *altered[id].pointer_mut(path).unwrap() = bad;
        assert_eq!(replay::audit(&doc, svg, &altered, &altered),
            Err("incompatible paths or outcomes at scope end"), "{path}");
    }
}

#[test]
fn scope_outcomes_owner_in_a_chain() {
    // The selected String is dropped at either bb10[1] or bb9[7]. The body
    // doesn't use x, so the two ends share a mark.
    let src = include_str!("../../rustviz-plugin/tests/edition2024/closure_keeps_param_borrow_1419.rs")
        .replacen(r#"println!("{}", x);"#, r#"println!("full");"#, 1);
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "owner_in_a_chain", &src, true);
    paired_exit_in(&svg, log["records"].as_array().unwrap(), "x@b3_p0@L11:dot:", "x", true);
}

#[test]
fn scope_outcomes_owner_after_several_tests() {
    // The write to x3 precedes the bb11 switch. Both continuations
    // drop x3 before StorageDead. Neither is the earlier failed let.
    paired_exit("edition2024/let_chain_join_before_if_1460", "x3@L23:dot:", "x3", true);
}

#[test]
fn scope_outcomes_reference_after_question_mark() {
    // bb19 selects bb20 or bb24. The reference ends without a drop.
    paired_exit("edition2024/rv3_1955_13", "x@L18:dot:", "x", false);
}

#[test]
fn scope_outcomes_after_guard() {
    // The guard borrows x. StorageDead of x itself occurs at bb6[2]
    // on failure and bb8[2] after the call on success.
    paired_exit("p4_note_review", "x@b7_p0@L13:dot:", "x", false);
}

#[test]
fn scope_outcomes_after_test_of_a_temporary() {
    paired_exit("match_guard_temporary_1167", "s@L26:dot:", "s", false);
}

#[test]
fn scope_outcomes_or_pattern_assigns_the_same_local() {
    // Whichever match supplied x, the subsequent test of b selects
    // one drop of x. It does not imply that y was also bound.
    paired_wording(r#"fn pair(a: (Option<String>, Option<String>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        y.len()
    } else {
        b.map_or(0, |s| s.len())
    }
}"#, &[("x@L4:dot:", "x goes out of scope on both paths. Its resource is dropped.",
         "x goes out of scope on both paths. Resource dropped.")]);
}

#[test]
fn scope_outcomes_loop_negation_tests_the_call_result() {
    // !line.is_empty() in the source. The MIR switch uses is_empty's
    // unnegated result. bb5[3] drops line and bb6[1] moves it to _0.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "loop_value_returned_1171");
    let doc = Document::parse(&svg).unwrap();
    let node = doc.descendants().find(|n|
        n.attribute("data-rv-id").is_some_and(|s| s.starts_with("line@L15:dot:"))).unwrap();
    let exit = doc.descendants().find(|n|
        n.attribute("data-rv-id")==Some("line@L13:dot:exit_path_move+exit_path_scope_end")).unwrap();
    let when = "When line.is_empty() is false, ";
    for (attr, outcome, moved, end) in [
        (replay::TEXT, "Its resource is dropped.", "line’s resource has moved. You can’t use line.",
            "line goes out of scope. This String value isn’t Copy."),
        (replay::BRIEF, "Resource dropped.", "line moved. Unusable.",
            "line leaves scope. line has a non-Copy type."),
    ] {
        assert_eq!(node.attribute(attr).unwrap(),
            format!("On each pass where line.is_empty() is true, line goes out of scope. {outcome}"));
        let words=exit.attribute(attr).unwrap();
        assert_eq!(words, format!("{when}{moved} {when}{end}"));
        assert!(words.contains("moved") && !words.contains("dropped"));
    }
    assert!(rows.iter().any(|r| r["fact"]["kind"] == "Consumed" &&
        r["witness"] == "Point(At(bb6[1]))" && r["mark"] == "line@L13:dot:exit_path_move+exit_path_scope_end" &&
        r["cue"]["LoopPass"]["condition"]["CallTest"]["value"] == false));
    assert!(rows.iter().any(|r| r["fact"]["kind"]=="StorageEnd" &&
        r["witness"]=="Point(At(bb8[0]))" && r["mark"]=="line@L13:dot:exit_path_move+exit_path_scope_end" &&
        r["cue"]["LoopPass"]["condition"]["CallTest"]["value"]==false));
    assert!(rows.iter().any(|r| r["fact"]["kind"]=="Move" &&
        r["cue"]["LoopPass"]["condition"]["CallTest"]["value"]==false &&
        r["witness"]=="Point(At(bb6[1]))" &&
        r["explain"]=="When line.is_empty() is false, move from line to the return value."));
}

#[test]
fn capture_transfer_argument_and_invocation_end_have_different_witnesses() {
    // b5 bb1[4] reads _1.0 into _5. bb1[5] passes _5 to mem::drop.
    // bb2[4] is the vacuous drop of the FnOnce environment.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "clos1_capture_events");
    let doc = Document::parse(&svg).unwrap();
    let index = |id: &str| rows.iter().position(|r| r["body"] == 5 &&
        r["mark"].as_str().unwrap().starts_with(id)).unwrap();
    let (i, j) = (index("v@L20:dot:"), index("v@L22:dot:"));
    let call = "Inside the closure, move from the captured v to drop.";
    assert_eq!(rows[i]["fact"]["to"]["Call"]["explicit_drop"], true);
    assert!(!svg.contains("Rust forbids calling Drop::drop directly."));
    assert_eq!(rows[i]["route"], json!(["bb1[4]", "bb1[5]"]));
    assert_eq!(rows[i]["fact"]["to"]["Call"]["argument"], 1);
    assert_eq!(rows[j]["capture_moved"], "bb1[4]");
    assert_eq!(rows[j]["witness"], "Point(At(bb2[4]))");
    for (style, empty) in [
        ("explain", "Inside the closure, nothing is left to drop from the captured v on return."),
        ("brief", "Inside the closure, nothing left to drop from the captured v on return."),
    ] {
        assert_eq!(rows[i][style], call);
        assert_eq!(rows[j][style], empty);
    }
    for (n, path, value) in [
        (i, "/route/1", json!("bb1[4]")),
        (i, "/fact/to/Call/argument", json!(0)),
        (i, "/fact/to/Call/at", json!("bb2[4]")),
        (i, "/fact/source/id/local", json!(2)),
        (j, "/capture_moved", json!("bb1[5]")),
        (j, "/capture/field", json!(1)),
        (j, "/fact/moves", json!([])),
    ] {
        let mut bad = rows.clone();
        *bad[n].pointer_mut(path).unwrap() = value;
        assert_eq!(replay::audit(&doc, &svg, &bad, &bad), Err("different capture transfer"), "{path}");
    }
}

#[test]
fn capture_transfer_explicit_drop_in_a_passed_closure() {
    // Dropping s consumes it inside the closure. The empty drop is later.
    check("closure_arg_move_captures", &[("s@L26:dot:",
        "Inside the closure, move from the captured s to drop. Inside the closure, nothing is left to drop from the captured s on return.",
        "Inside the closure, move from the captured s to drop. Inside the closure, nothing left to drop from the captured s on return.")],
        &["no destructor runs for the captured s here", "No drop of the captured s here"]);
}

#[test]
fn capture_transfer_whole_struct_goes_to_the_named_input() {
    // show's parameter is x: P, and the closure supplies all of p.
    let words = "Inside the closure, move from the captured p to x in show.";
    check("closure_whole_struct_capture", &[("p@L9:dot:", words, words)], &[]);
}

#[test]
fn capture_transfer_copy_uses_the_second_argument_after_the_receiver() {
    // Fn borrows seed. bb1[5] copies it, bb1[6] consumes the scratch
    // operand. Only the scratch is moved. The receiver of push is v.
    let words = "Inside the closure, copy from the captured seed to push.";
    check("shapes/v13_s45_closure_returns_local", &[("seed@L7:dot:", words, words)],
        &["move from the captured seed"]);
}

#[test]
fn capture_transfer_return_leaves_no_resource_in_the_environment() {
    // b4 bb0[0] supplies _0, not an argument. bb0[1] drops _1.
    check("c13_02_fnonce_move_return", &[("s@L3:dot:",
        "Inside the closure, move from the captured s to the return value. Inside the closure, nothing is left to drop from the captured s on return.",
        "Inside the closure, move from the captured s to the return value. Inside the closure, nothing left to drop from the captured s on return.")], &[]);
}

#[test]
fn capture_transfer_two_destinations_on_the_same_dot() {
    // b25 _2 = copy _1.0 (return_it). bb0 SwitchInt 0 -> bb2
    // passes _1.1 to onward. bb1 moves that same field into _0.
    let yes = "Inside the closure, when the captured return_it is true, move from the captured held to the return value.";
    let no = "Inside the closure, in the else branch, move from the captured held to value in onward.";
    check("rv3_closure_review", &[("held@b24_p1@L73:dot:", yes, yes), ("held@b24_p1@L73:dot:", no, no)], &[]);
}

#[test]
fn capture_transfer_enclosing_condition_does_not_rename_the_closure_move() {
    // The captured s is an operand of mem::drop in the inner body.
    // The outer s is consumed by the closure only when abort is true.
    paired_wording(r#"fn run(abort: bool, s: String) -> String {
    if abort {
        let consume = move || drop(s);
        consume();
        return String::from("aborted");
    }
    s
}"#, &[("s@L3:dot:",
        "When abort is true, s’s resource has moved. You can’t use s. Inside the closure, move from the captured s to drop.",
        "When abort is true, s moved. Unusable. Inside the closure, move from the captured s to drop.")]);
}

#[test]
fn capture_transfer_shadow_input_keeps_the_declaring_binding() {
    // The aggregate consumes the second u. In the closure _1.0 is
    // that binding both when passed to drop and when absent on return.
    check("shadow_closure_fate", &[("u₂@L7:dot:",
        "Inside the closure, move from the captured u₂ to drop. Inside the closure, nothing is left to drop from the captured u₂ on return.",
        "Inside the closure, move from the captured u₂ to drop. Inside the closure, nothing left to drop from the captured u₂ on return.")],
        &["the captured u ", "the captured u."]);
}

#[test]
fn capture_transfer_shadow_borrow_and_drop_follow_the_same_definition() {
    // The m and h used inside the closures are second bindings.
    // The borrow of b names the first binding even after b is shadowed.
    check("shadow_matrix_closures", &[
        ("m₂@L24:dot:", "len borrows the captured m₂ immutably.",
            "immutable borrow of the captured m₂ for len."),
        ("m₂@L24:dot:", "the immutable borrow of the captured m₂ ends when len returns.",
            "the immutable borrow of the captured m₂ ends on return from len."),
        ("h₂@L53:dot:", "Rust drops the captured h₂ as part of the closure.",
            "the captured h₂ dropped with the closure."),
        ("b@b9_p0@L31:dot:", "len borrows the captured b immutably.",
            "immutable borrow of the captured b for len."),
    ], &["the captured m ", "the captured h ", "the captured b₂"]);
}

#[test]
fn nested_exhaustion_at_an_enclosing_brace() {
    check("approx_loop_nested_853", &[("row@L15:dot:",
        "When the loop on L12 runs out of items, row goes out of scope.",
        "When the loop on L12 runs out of items, row leaves scope.")],
        &["When the loop runs out of items, row", "When the loop on L11 runs out of items, row"]);
}

fn check_loop_drop(data: &Value, target: &str, at: &str, binding: &str, label: &str) {
    let p = data["records"].as_array().unwrap().iter().find(|r| {
        r["mark"].as_str().is_some_and(|m| m.starts_with(target))
            && r["fact"]["kind"] == "Drop" && r["witness"] == format!("Point(At({at}))")
    }).unwrap();
    assert_eq!(p["label"], label);
    assert_eq!(p["explain"], format!("{label}{binding} goes out of scope. Its resource is dropped."));
    assert_eq!(p["brief"], format!("{label}{binding} goes out of scope. Resource dropped."));
}

#[test]
fn nested_exhaustion_hidden_row_and_explicit_break() {
    // The L5 next() on display (physical L6) takes bb13 -> bb15.
    // The break instead goes through bb20 then bb28, never bb17.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "outer_break", r#"const PRIVATE: usize = 1; // rustviz: hide
fn main() {
    let mut total = 0;
    'outer: for i in 0..3 {
        let a = String::from("a");
        for j in 0..3 {
            let b = String::from("b");
            if i * j == 2 { break 'outer; }
            total += b.len() + a.len();
        }
    }
    println!("{}", total);
}"#, true);
    check_loop_drop(&data, "a@L10:dot:", "bb17[6]", "a", "When the loop on L5 runs out of items, ");
    check_loop_drop(&data, "a@L7:dot:exit_path_drop", "bb28[7]", "a", "When i * j == 2, ");
}

#[test]
fn nested_exhaustion_with_while_outside() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "outer_while", r#"fn main() {
    let mut i = 0;
    'outer: while i < 3 {
        let a = String::from("a");
        for j in 0..3 {
            if i + j == 3 { break 'outer; }
        }
        i += a.len();
    }
    println!("{}", i);
}"#, true);
    check_loop_drop(&data, "a@L9:dot:", "bb17[3]", "a", "When the loop on L5 runs out of items, ");
    check_loop_drop(&data, "a@L6:dot:exit_path_drop", "bb14[10]", "a", "In the if i + j == 3 branch, ");
}

#[test]
fn nested_exhaustion_shared_header_line() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "shared_line", r#"fn main() {
    let mut total = 0;
    for i in 0..3 { let a = String::from("a"); for j in 0..i {
            total += j + a.len();
        }
    }
    println!("{}", total);
}"#, true);
    check_loop_drop(&data, "a@L6:dot:", "bb17[6]", "a", "When the inner loop runs out of items, ");
}

#[test]
fn nested_exhaustion_three_levels() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "three_levels", r#"fn main() {
    let mut total = 0;
    for i in 1..3 {
        let a = String::from("a");
        for j in 1..i {
            let b = String::from("b");
            for k in 0..j {
                total += k + a.len() + b.len();
            }
        }
    }
    println!("{}", total);
}"#, true);
    check_loop_drop(&data, "a@L11:dot:", "bb17[6]", "a", "When the loop on L5 runs out of items, ");
    check_loop_drop(&data, "b@L10:dot:", "bb26[6]", "b", "When the loop on L7 runs out of items, ");
}

#[test]
fn nested_exhaustion_final_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "sibling_loop", r#"fn main() {
    let mut total = 0;
    for i in 1..3 {
        let a = String::from("a");
        for j in 1..i {
            total += j + a.len();
        }
        for k in 0..i {
            total += k + a.len();
        }
    }
    println!("{}", total);
}"#, true);
    check_loop_drop(&data, "a@L11:dot:", "bb28[6]", "a", "When the loop on L8 runs out of items, ");
}

#[test]
fn assertion_report_only_loan_and_direct_use() {
    // The false edge of the pointer comparison leads directly to
    // core::panicking::panic. Both legs have real NLL boundaries.
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_with_census(d.path(), "alias_d_other", true);
    let internal = side["internal"].as_array().unwrap();
    let hidden = |kind: &str, name: &str| internal.iter().any(|r| {
        let fact = &r["fact"];
        r["witness"] == "Edge(bb2[0], bb4[0])" && fact["kind"] == kind
            && (fact["holder"]["name"] == name || fact["loan"]["source"]["name"] == name)
            && r["cue"]["AssertFailure"]["mac"] == "assert"
    });
    assert!(hidden("End","q"));
    assert!(hidden("DirectLimit","second"));
    assert!(!svg.contains("If this assert! fails"));
    assert!(side["records"].as_array().unwrap().iter().any(|r|
        r["witness"] == "Edge(bb3[14], bb5[0])" && r["fact"]["kind"] == "End"
            && r["fact"]["loan"]["index"] == 8));
}

#[test]
fn assertion_report_only_temporary_has_a_normal_twin() {
    for (fixture, local, normal, failed) in [
        ("d2_projected_drop_outcomes", 25, "bb15[1]", "bb16[1]"),
        ("rv3_review_copy_try", 26, "bb9[1]", "bb10[1]"),
        ("rv3_review_value_results", 4, "bb4[1]", "bb5[1]"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (_, side) = render_with_census(dir.path(), fixture, true);
        let is_drop = |r:&Value, at:&str| r["witness"] == format!("Point(At({at}))")
            && r["fact"]["kind"] == "Drop" && r["fact"]["temporary"] == true
            && r["fact"]["place"]["id"]["local"] == local;
        let printed = side["records"].as_array().unwrap();
        let report = side["internal"].as_array().unwrap().iter()
            .find(|r| is_drop(r,failed)).unwrap_or_else(||panic!("missing failure proof in {fixture}"));
        assert!(report["cue"].to_string().contains("AssertFailure"));
        assert!(!printed.iter().any(|r| is_drop(r,failed)));
        let plain = printed.iter().find(|r| is_drop(r,normal)).unwrap();
        assert_eq!(plain["explain"], "Rust drops this temporary here.");
        assert_eq!(plain["brief"], "This temporary dropped.");
    }
}

fn check_jump_end(data: &Value, name: &str, line: usize, at: &str, when: &str) {
    let mark = format!("{name}@L{line}:dot:");
    let p = data["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "StorageEnd"
                && r["witness"] == format!("Point(At({at}))")
                && r["mark"].as_str().is_some_and(|m| m.starts_with(&mark))
        })
        .unwrap_or_else(|| panic!("missing {mark} end at {at}"));
    assert_eq!(p["label"], when);
    assert_eq!(p["explain"], format!("{when}{name} goes out of scope."));
    assert_eq!(p["brief"], format!("{when}{name} leaves scope."));
}

#[test]
fn jump_end_test_before_mutating_loop() {
    // The test in bb2 admits the empty string. bb6 writes through
    // &mut s, so the comparison in bb9 can see a different length.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "precursor", r#"fn change(s: &mut String) -> &String {
    if s.is_empty() { s.push_str("abc"); } else { s.clear(); }
    s
}
fn lend(s: &mut String) -> &mut String { s }
fn main() {
    let mut s = String::new();
    'blk: {
        if s.len() > 1 { break 'blk; }
        loop {
            let r = change(&mut s);
            let m2 = lend(&mut s);
            if m2.len() > 2 {
                continue;
            }
            break;
        }
    }
    println!("{s}");
}"#, true);
    for (name, point) in [("r", "bb10[4]"), ("m2", "bb10[3]")] {
        check_jump_end(&data, name, 14, point, "On each pass where m2.len() > 2, ");
        let mark = format!("{name}@L14:dot:");
        let end = data["records"].as_array().unwrap().iter().find(|p| {
            p["fact"]["kind"] == "StorageEnd"
                && p["mark"].as_str().is_some_and(|m| m.starts_with(&mark))
        }).unwrap();
        assert_eq!(end["cue"]["All"][0][2]["Comparison"]["written"], "s.len() > 1");
        assert_eq!(end["cue"]["All"][0][2]["Comparison"]["value"], false);
        assert_eq!(end["cue"]["All"][1][2]["Comparison"]["written"], "m2.len() > 2");
        assert_eq!(end["cue"]["All"][1][2]["Comparison"]["value"], true);
    }
}

#[test]
fn jump_end_two_separate_decisions() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "a13",
        r#"fn main() {
    let mut v = Vec::new();
    for n in 0..10 {
        let s = String::from("x");
        if n == 3 {
            v.push(s);
            continue;
        }
        if n == 6 {
            drop(s);
            break;
        }
        println!("{}", s);
    }
    println!("{}", v.len());
}"#,
        true,
    );
    // The move into v reaches bb23. The move into drop reaches bb21.
    for (name, slot) in [("s", 0), ("n", 1)] {
        check_jump_end(
            &data,
            name,
            7,
            &format!("bb23[{slot}]"),
            "On each pass where n == 3, ",
        );
        check_jump_end(
            &data,
            name,
            11,
            &format!("bb21[{slot}]"),
            "When n != 3 and n == 6, ",
        );
    }
}

#[test]
fn jump_end_nested_fallthrough() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "a14",
        r#"fn main() {
    let mut keep = Vec::new();
    for n in 0..10 {
        let s = String::from("x");
        if n > 3 {
            if n < 6 {
                keep.push(s);
                continue;
            }
        }
        println!("{}", s);
    }
    println!("{}", keep.len());
}"#,
        true,
    );
    // bb10 -> bb15 or bb11 -> bb14 reaches the normal drop.
    // On the other route, bb12 moves _14 into push. ElaborateDrops
    // sends the push continuation to the backedge with no drop of _14.
    check_loop_drop(
        &data,
        "s@L12:dot:",
        "bb19[7]",
        "s",
        "When n <= 3 or n >= 6, ",
    );
    check_jump_end(&data, "n", 12, "bb20[1]", "When n <= 3 or n >= 6, ");
    for (name, at) in [("n", "bb21[1]"), ("s", "bb21[0]")] {
        check_jump_end(&data, name, 8, at, "On each pass where n > 3 and n < 6, ");
    }
    assert!(!data["records"].as_array().unwrap().iter().any(|r| {
        r["mark"]
            .as_str()
            .is_some_and(|m| m.starts_with("s@L8:dot:"))
            && r["fact"]["kind"] == "Drop"
    }));
}

#[test]
fn jump_end_match_arm() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "a33",
        r#"fn main() {
    let mut out = Vec::new();
    for n in 0..8 {
        let s = n.to_string();
        match n {
            3 => out.push(s),
            6 => break,
            _ => println!("{}", s),
        }
    }
    println!("{}", out.len());
}"#,
        true,
    );
    check_jump_end(&data, "n", 7, "bb22[1]", "When n == 6, ");
}

#[test]
fn jump_end_nested_bindings() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "a34",
        r#"fn main() {
    let mut total = 0;
    'outer: for i in 0..3 {
        let a = String::from("a");
        for j in 0..3 {
            let b = String::from("b");
            if i * j == 2 { break 'outer; }
            total += b.len() + a.len();
        }
    }
    println!("{}", total);
}"#,
        true,
    );
    // Both loops are crossed by the unit assignment at bb20[1].
    // Each comparison operand keeps its own copy on the exit dot.
    for (name, at) in [("i", "bb29[1]"), ("j", "bb28[1]")] {
        check_jump_end(&data, name, 7, at, "When i * j == 2, ");
        assert!(data["records"].as_array().unwrap().iter().any(|r| {
            r["mark"]
                .as_str()
                .is_some_and(|m| m.starts_with(&format!("{name}@L7:dot:")))
                && r["fact"]["kind"] == "Copy"
        }));
    }
}

#[test]
fn jump_end_inner_break_only() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "b01",
        r#"fn main() {
    let mut total = 0;
    for i in 0..3 {
        let a = String::from("a");
        for j in 0..3 {
            if i * j == 2 { break; }
            total += a.len();
        }
    }
    println!("{}", total);
}"#,
        true,
    );
    check_jump_end(&data, "j", 6, "bb19[4]", "On each pass where i * j == 2, ");
}

#[test]
fn jump_end_branch_without_drop() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "b02",
        r#"fn main() {
    let mut total = 0;
    for i in 0..3 {
        let a = String::from("a");
        if i == 2 { break; }
        total += a.len();
    }
    println!("{}", total);
}"#,
        true,
    );
    // Only bb14 returns to bb2. The true branch drops a on bb10,
    // ends i on bb15, then leaves the loop through bb16.
    check_jump_end(&data, "i", 5, "bb15[1]", "When i == 2, ");
    check_jump_end(
        &data,
        "i",
        7,
        "bb14[1]",
        "On each pass where (i == 2) is false, ",
    );
}

#[test]
fn jump_end_labelled_while() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "b04",
        r#"fn main() {
    let mut i = 0;
    'outer: while i < 3 {
        let a = String::from("a");
        for j in 0..3 {
            if i + j == 3 { break 'outer; }
        }
        i += a.len();
    }
    println!("{}", i);
}"#,
        true,
    );
    check_jump_end(&data, "j", 6, "bb14[3]", "In the if i + j == 3 branch, ");
}

#[test]
fn jump_end_two_drops() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "continue_drops_loop_locals_in_reverse_order",
        r#"// A loop exit during this iteration.
struct Guard(usize);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn scan() {
    for i in 0..3 {
        let _first = Guard(i);
        let _second = Guard(i + 10);
        if i == 1 {
            continue;
        }
        let _third = Guard(i + 20);
    }
}

fn main() {
    scan();
}"#,
        true,
    );
    // bb10 -> bb16 -> bb17. Both destructors precede the backedge.
    let condition = "On each pass where i == 1, ";
    check_loop_drop(&data, "_second@L12:dot:", "bb10[3]", "_second", condition);
    check_loop_drop(&data, "_first@L12:dot:", "bb16[1]", "_first", condition);
    check_jump_end(&data, "i", 12, "bb17[1]", condition);
}

#[test]
fn jump_end_short_circuit() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "break_outer_labeled_loop_drops_two_nested_scopes",
        r#"// A loop exit during this iteration.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run() {
    'outer: for i in 0..2u8 {
        let _g_outer = Guard(i);
        for j in 0..2u8 {
            let _g_inner = Guard(10 + j);
            if i == 0 && j == 1 {
                break 'outer;
            }
        }
    }
}

fn main() {
    run();
}"#,
        true,
    );
    let condition = "When i == 0 and j == 1, ";
    check_jump_end(&data, "i", 13, "bb26[1]", condition);
    check_jump_end(&data, "j", 13, "bb25[1]", condition);
    check_loop_drop(&data, "_g_outer@L13:dot:", "bb25[7]", "_g_outer", condition);
}

#[test]
fn jump_end_character_test() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "labeled_loop_borrow_released_on_break_outer",
        r#"// A loop exit during this iteration.
fn find_and_clear(v: &mut Vec<String>) -> usize {
    let mut found_len = 0;
    'outer: for i in 0..v.len() {
        let r: &str = &v[i];
        for ch in r.chars() {
            if ch == 'x' {
                found_len = r.len();
                break 'outer;
            }
        }
    }
    v.clear();
    found_len
}

fn main() {
    let mut v = vec![String::from("ab"), String::from("xy")];
    let _ = find_and_clear(&mut v);
}"#,
        true,
    );
    check_jump_end(&data, "ch", 9, "bb22[5]", "When ch == 'x', ");
    check_jump_end(&data, "r", 9, "bb22[12]", "When ch == 'x', ");
}

#[test]
fn jump_end_book_range_break() {
    // bb10[1] writes () on the break, then bb10[4] ends _12.
    check(
        "m_10_for_range_break",
        &[(
            "i@L5:dot:",
            "When i == 3, i goes out of scope.",
            "When i == 3, i leaves scope.",
        )],
        &[],
    );
}

#[test]
fn jump_end_column_reused_by_two_loops() {
    // This terminal is before bb20[6]. The later n uses _56.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(dir.path(), "for_tuple_pattern_move", true);
    check_jump_end(&data, "n", 5, "bb21[1]", "If the loop gets an item, ");
    check_loop_drop(&data, "s@L5:dot:", "bb20[7]", "s", "If the loop gets an item, ");
}

#[test]
fn jump_end_after_an_earlier_iterator() {
    // bb4[3] finishes the previous for loop. Only bb23[6]
    // chooses between breaking and creating late in this loop.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(dir.path(), "intj_d33_pass_guard", true);
    let label = "On each pass where (n > 3) is false, ";
    check_loop_drop(&data, "late@L17:dot:", "bb29[7]", "late", label);
    let entry = data["records"].as_array().unwrap().iter().find(|p| {
        p["mark"] == "late@L15:dot:acquire" && p["witness"] == "Point(AfterNormal(bb25[5]))"
    }).unwrap();
    assert_eq!(entry["cue"]["All"][0][2]["Enum"]["choice"]["Next"], "None");
    assert_eq!(entry["cue"]["All"][1][2]["Comparison"]["value"], false);
    assert_eq!(entry["explain"], format!("{label}late now owns a String."));
    assert_eq!(entry["brief"], format!("{label}late owns a String."));
}

#[test]
fn jump_end_after_an_earlier_loop() {
    // _1 is incremented again before bb12. The previous loop's
    // n == 3 is not a condition on the new value.
    let dir = tempfile::tempdir().unwrap();
    // On the true edge from bb12, _9 = move _11 precedes StorageDead(_11).
    let (svg, data) = render_with_census(dir.path(), "loop_break_value_local", true);
    let mark = "j@L21:dot:exit_path_move+exit_path_scope_end";
    let when = "When n == 6, ";
    let jump = data["records"].as_array().unwrap().iter()
        .filter(|r| r["mark"] == mark).collect::<Vec<_>>();
    assert_eq!(jump.len(), 2);
    assert_eq!(jump[0]["fact"]["kind"], "Consumed");
    assert_eq!(jump[0]["witness"], "Point(At(bb13[1]))");
    assert_eq!(jump[0]["label"], when);
    assert_eq!(jump[1]["fact"]["kind"], "StorageEnd");
    assert_eq!(jump[1]["witness"], "Point(At(bb15[0]))");
    assert_eq!(jump[1]["label"], when);
    assert_eq!(jump[1]["explain"], format!("{when}j goes out of scope."));
    assert_eq!(jump[1]["brief"], format!("{when}j leaves scope."));
    let doc = Document::parse(&svg).unwrap();
    let dot = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(mark)).unwrap();
    assert_eq!(dot.attribute(replay::TEXT).unwrap(),
        format!("{when}j’s resource has moved to q. You can’t use j. {when}j goes out of scope."));
    assert_eq!(dot.attribute(replay::BRIEF).unwrap(),
        format!("{when}j moved to q. Unusable. {when}j leaves scope."));
    check_loop_drop(
        &data,
        "j@L23:dot:",
        "bb14[2]",
        "j",
        "On each pass where (n == 6) is false, ",
    );
    assert!(!data["records"].as_array().unwrap().iter().any(|r| {
        ["explain", "brief"]
            .iter()
            .any(|&k| r[k].as_str().unwrap().contains("n == 3 and"))
    }));
}

#[test]
fn jump_end_tuple_break_after_an_earlier_loop() {
    check(
        "loop_break_value_cond_receivers",
        &[(
            "m@L23:dot:",
            "When n == 6, m now holds an i32.",
            "When n == 6, m holds an i32.",
        )],
        &["n == 3 and n == 6"],
    );
}

#[test]
fn jump_end_no_same_column_terminal() {
    // n changes between the header and the inner comparison.
    // Only n has a dot on L9. Both loans have already ended.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(dir.path(), "issue_1909_named_lender", true);
    for (name, at) in [("m2", "bb6[3]"), ("r", "bb6[2]")] {
        check_jump_end(&data, name, 10, at, "On the continue at L9, when n > 0, ");
    }
}

#[test]
fn jump_end_method_with_character() {
    check(
        "rtfix1_rt18_iter_mut_break_keep_ref",
        &[(
            "w@L11:dot:",
            "In the if w.starts_with('b') branch, w goes out of scope.",
            "In the if w.starts_with('b') branch, w leaves scope.",
        )],
        &[],
    );
}

#[test]
fn jump_end_conditional_drop_and_uninitialized_scope() {
    // The elaborated normal path can test a flag. Going out of
    // scope is certain, but a destructor is not.
    check(
        "exit_maybe_init_1436",
        &[
            (
                "s@b6_p2@L43:dot:",
                "When x &gt; 2, the scope for s ends here.",
                "When x &gt; 2, end of scope for s.",
            ),
            (
                "s@b6_p2@L46:dot:",
                "In the if x &gt; 3 branch, the scope for s ends here.",
                "In the if x &gt; 3 branch, end of scope for s.",
            ),
            (
                "s@b6_p2@L46:dot:",
                "In the if x &gt; 3 branch, Rust checks a drop flag",
                "In the if x &gt; 3 branch, s dropped if initialized.",
            ),
        ],
        &[],
    );
}

#[test]
fn jump_end_after_nested_move() {
    // The SVG attribute contains HTML for the viewer. Its second
    // decoding displays x > 1.
    check(
        "exit_maybe_moved_1194",
        &[(
            "k@L71:dot:",
            "When x &gt; 1, Rust checks a drop flag and drops k only if it still holds a value.",
            "When x &gt; 1, k dropped if initialized.",
        )],
        &[],
    );
}

fn check_field_at_continue(
    data: &Value,
    binding: &str,
    lines: (usize, usize),
    at: &str,
    death: &str,
    test: &str,
) {
    let (jump, lexical) = lines;
    // (The number itself only goes out of scope: its guard is dropped.)
    let mark = format!("{binding}.0@L{jump}:dot:exit_path_scope_end");
    let records = data["records"].as_array().unwrap();
    let echo = records
        .iter()
        .find(|r| r["mark"] == mark && r["witness"] == format!("Point(At({at}))"))
        .expect("the field still needs its own scope explanation");
    let prefix = format!("On each pass where {test}, {binding}.0");
    let brace = format!("{binding}.0@L{lexical}:dot:owner_go_out_of_scope");
    assert!(records.iter().any(|r| r["mark"] == brace && r["witness"] != echo["witness"]));
    assert!(!records.iter().any(|r| r["mark"] == brace && r["witness"] == echo["witness"]));
    assert_eq!(
        echo["explain"],
        format!("{prefix} goes out of scope with {binding}.")
    );
    assert_eq!(
        echo["brief"],
        format!("{prefix} leaves scope with {binding}.")
    );
    let link = &echo["fact"]["label"]["Related"];
    assert_eq!(link["component"][1], death);
    let owner = &records[link["original"].as_u64().unwrap() as usize];
    assert_eq!(owner["witness"], echo["witness"]);
    assert_eq!(owner["scope_end"], death);
    assert_eq!(
        owner["mark"],
        format!("{binding}@L{jump}:dot:exit_path_drop")
    );
}

#[test]
fn jump_end_field_on_an_ordinary_continue() {
    // bb16 drops _12 after the later binding. The first instruction
    // of bb17 retires _12 and the back edge returns to bb2.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "continue_field",
        r#"// Two guards before the continue, one after.
struct Guard(usize);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn scan() {
    for i in 0..3 {
        let _first = Guard(i);
        let _second = Guard(i + 10);
        if i == 1 {
            continue;
        }
        let _third = Guard(i + 20);
    }
}

fn main() {
    scan();
}"#,
        true,
    );
    check_field_at_continue(&data, "_first", (12, 15), "bb16[1]", "bb17[0]", "i == 1");
}

#[test]
fn jump_end_field_on_a_labeled_continue() {
    // bb21 drops the outer guard even though the continue
    // originates in the inner loop. bb22 returns to bb2.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "labeled_continue_field",
        r#"// One guard in each loop.
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn run() {
    'outer: for i in 0..2u8 {
        let _g_outer = Guard(i);
        for j in 0..2u8 {
            let _g_inner = Guard(j);
            if j == 0 {
                continue 'outer;
            }
        }
    }
}

fn main() {
    run();
}"#,
        true,
    );
    check_field_at_continue(&data, "_g_outer", (13, 16), "bb21[7]", "bb22[0]", "j == 0");
    // The inner guard's number has a mark on the continue as well.
    let echo = data["records"].as_array().unwrap().iter()
        .find(|r| r["mark"] == "_g_inner.0@L13:dot:exit_path_scope_end").unwrap();
    assert_eq!(echo["explain"], "On each pass where j == 0, _g_inner.0 goes out of scope with _g_inner.");
    assert_eq!(echo["brief"], "On each pass where j == 0, _g_inner.0 leaves scope with _g_inner.");
}

// The proof keeps operand positions. Only the displayed number
// counts arguments inside a method call's parentheses.
fn assert_input(
    rows: &[Value],
    kind: &str,
    mark: &str,
    witness: &str,
    position: usize,
    explain: &str,
    brief: &str,
) {
    let p = rows.iter().find(|r| {
        r["mark"].as_str().is_some_and(|id| id.starts_with(mark))
            && r["witness"] == witness
            && r["fact"]["kind"] == kind
    }).unwrap_or_else(|| panic!("missing argument {position} on {mark} at {witness}"));
    assert_eq!(p["explain"], explain);
    assert_eq!(p["brief"], brief);
    assert_eq!(p["input"]["written_argument"], position);
}

#[test]
fn source_arguments_saved_before_reassignment() {
    // bb6[10] puts the reference to the original *p in _11.
    // bb7[1] passes _11 between the receiver and the length.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "saved", r#"struct Source;
impl Source {
    fn add(&self, out: &mut Vec<usize>, n: usize) {
        out.push(n);
    }
}
fn main() {
    let mut left = vec![1];
    let mut right = vec![2];
    let mut p = &mut left;
    Source.add(p, { p = &mut right; p.len() });
    println!("{left:?} {right:?}");
}"#, true);
    let rows = data["records"].as_array().unwrap();
    assert_input(rows, "Activate", "p@L11:dot:", "Point(At(bb7[1]))", 1,
        "add uses the mutable reference prepared earlier from *p for argument 1.",
        "add uses the mutable reference from *p for argument 1.");
    let earlier = rows.iter().find(|r| r["fact"]["kind"] == "Activate"
        && r["input"]["written_argument"] == 1).unwrap();
    assert_eq!(earlier["route"], serde_json::json!(["bb6[10]", "bb7[1]"]));
}

#[test]
fn source_arguments_generated_method() {
    // The add! expansion has a MethodCall(receiver, [key, from("a")]).
    // Its second expression initializes _6 on the bb2 -> bb3 edge.
    // bb3 moves _4, _5, _6 into insert in that order. No third argument.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "method_expansion", r#"use std::collections::BTreeMap;
macro_rules! add {
    ($m:expr, $x:expr) => { $m.insert($x, String::from("a")) }
}
macro_rules! put {
    ($m:expr, $key:expr,$val:expr) => { $m.insert($key,$val) }
}
fn main(){
    let mut m=BTreeMap::new();
    let key=String::from("x");
    add!(m,key);
    let v=String::from("y");
    put!(m,String::from("z"),v);
    let mut w=vec![];
    let x=String::from("a");
    put!(w,0,x);
    println!("{w:?} {m:?}");
}"#, true);
    let rows = data["records"].as_array().unwrap();
    assert_input(rows, "Relay", "add!>@L11:fn:", "Edge(bb2[7], bb3[0])", 2,
        "The result of a call in add! moves to argument 2 of insert.",
        "Move from a call in add!’s result to argument 2 of insert.");
}

#[test]
fn source_arguments_whole_macro_inputs() {
    // The last input is _5 from must_use at bb5 or _28 from
    // box_assume_init_into_vec_unsafe at bb15. Both HIR method
    // calls have two arguments after the receiver, including the
    // macro that created the value.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "macro_input", r#"fn main() {
    let mut v = Vec::new();
    let s = String::from("s");
    v.insert(0, format!("{s}"));
    let x = String::from("a");
    v.insert(line!() as usize - line!() as usize, x);
    let mut w = Vec::new();
    w.insert(0, vec![String::from("b")]);
}"#, true);
    let rows = data["records"].as_array().unwrap();
    assert_input(rows, "Relay", "insert>@L4:fn:", "Edge(bb5[3], bb6[0])", 2,
        "The result of format! moves to argument 2 of insert.",
        "Move from format!’s result to argument 2 of insert.");
    assert_input(rows, "Move", "x>insert@L6:arrow:", "Point(At(bb9[4]))", 2,
        "Move from x to argument 2 of insert.", "Move from x to argument 2 of insert.");
    assert_input(rows, "Relay", "insert>@L8:fn:", "Edge(bb15[1], bb16[0])", 2,
        r#"String::from("b")’s result moves into vector element 0. The result of vec! moves to argument 2 of insert."#,
        r#"String::from("b")’s result moves into vector element 0. Move from vec!’s result to argument 2 of insert."#);
}

#[test]
fn source_arguments_call_syntax() {
    // The value is operand 3 at both bb2 and bb4. In bb4
    // the receiver counts because it was written inside the call.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "forms", r#"fn main() {
    let mut v = Vec::new();
    v.insert(0, String::from("a"));
    Vec::insert(&mut v, 1, String::from("b"));
    let last = String::from("c");
    v.insert(2, last);
    println!("{v:?}");
}"#, true);
    let rows = data["records"].as_array().unwrap();
    assert_input(rows, "Relay", "insert>@L3:fn:", "Edge(bb1[5], bb2[0])", 2,
        "The result of String::from moves to argument 2 of insert.",
        "Move from String::from’s result to argument 2 of insert.");
    let qualified = rows.iter().find(|r| r["witness"]=="Edge(bb3[9], bb4[0])"
        && r["mark"].as_str().is_some_and(|m|m.starts_with("Vec::insert>@L4:fn:"))).unwrap();
    assert_eq!(qualified["explain"], "The result of String::from moves to argument 3 of insert.");
    assert_eq!(qualified["brief"], "Move from String::from’s result to argument 3 of insert.");
    assert_eq!(qualified["fact"]["argument"], 3);
    assert!(qualified["input"]["written_argument"].is_null());
    assert_input(rows, "Move", "last>insert@L6:arrow:", "Point(At(bb6[5]))", 2,
        "Move from last to argument 2 of insert.", "Move from last to argument 2 of insert.");
}

#[test]
fn source_arguments_key_and_value() {
    // bb4 receives &mut map, the key _6 and the aggregate _7.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), "positions", r#"use std::collections::BTreeMap;
struct Key(String);
fn main() {
    let mut map = BTreeMap::new();
    let one = String::from("k");
    let two = String::from("v");
    map.insert(one, Key(two));
    println!("{}", map.len());
}"#, true);
    let rows = data["records"].as_array().unwrap();
    assert_input(rows, "Move", "one>insert@L7:arrow:", "Point(At(bb3[5]))", 1,
        "Move from one to argument 1 of insert.", "Move from one to argument 1 of insert.");
    assert_input(rows, "Constructed", "(temporary)@L7:dot:", "Point(At(bb4[1]))", 2,
        "insert receives Key(…) as argument 2.", "insert receives Key(…) as argument 2.");
    let field = rows.iter().find(|r|r["witness"]=="Point(At(bb3[8]))"
        && r["input"]["written_argument"]==2).unwrap();
    for style in ["explain", "brief"] {
        assert!(field[style].as_str().unwrap().contains("first field of argument 2 of insert"));
    }
}

#[test]
fn source_arguments_multiline() {
    // bb4 takes _5, _6, 3. Operand 2 is the result of v.len() on L6.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "crfix2_twophase_multirow");
    assert_input(&rows, "Relay", "v@L6:call:", "Edge(bb3[8], bb4[0])", 1,
        "The len result for v goes to argument 1 of insert.",
        "Transfer of len’s result for v to argument 1 of insert.");
}

#[test]
fn source_arguments_explicit_reborrow() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "downgraded_ref_into_holder_1570");
    assert_input(&rows, "Borrow", "r3@L37:call:", "Point(At(bb3[7]))", 2,
        "Argument 2 of insert receives an immutable reborrow of *r3.",
        "Immutable reborrow of *r3 for argument 2 of insert.");
}

#[test]
fn source_arguments_nested_aggregate() {
    // The trait call in both has no named parameter pattern.
    // At bb1[13] the first argument is the array, the second is &extra.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "known_bugs/1689_kept_field_loans");
    assert_input(&rows, "Handoff", "p@b17_p1.0@L39:dot:", "Point(At(bb1[6]))", 1,
        "This provides an immutable reference to p.0 for element 0 of argument 1 of save.",
        "An immutable reference to p.0 supplies element 0 of argument 1 of save.");
    assert_input(&rows, "Borrow", "extra@b17_p1@L39:call:", "Point(At(bb1[11]))", 2,
        "Argument 2 of save receives an immutable reborrow of &extra.",
        "Immutable reborrow of &extra for argument 2 of save.");
    assert!(!svg.to_lowercase().contains("argument 3 of save"));
}

#[test]
fn source_arguments_end_keeps_call() {
    // The end on bb10 does not take its position from the print call.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "known_bugs/1732_stored_loan_kinds");
    assert_input(&rows, "Borrow", "k@L54:call:", "Point(At(bb3[10]))", 2,
        "Argument 2 of store receives an immutable reborrow of &k.",
        "Immutable reborrow of &k for argument 2 of store.");
    assert_input(&rows, "End", "k@L57:dot:", "Edge(bb10[4], bb11[0])", 2,
        "The immutable borrow of k used for argument 2 of store ends when the call in println! returns.",
        "The immutable borrow of k used for argument 2 of store ends on return in println!.");
    assert!(!svg.to_lowercase().contains("argument 3 of store"));
}

#[test]
fn source_arguments_one_field_initializer() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "struct_literal_moves_1143");
    assert_input(&rows, "Constructed", "a2>push@L23:fn:", "Point(At(bb3[1]))", 1,
        "push receives B { … }.", "push receives B { … }.");
    let caption = "On each pass, push receives B { … }.";
    assert_input(&rows, "Constructed", "a11>push@L79:fn:", "Point(At(bb11[1]))", 1, caption, caption);
}

#[test]
fn source_arguments_enum() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1632_extend_field_loan");
    assert_input(&rows, "Constructed", "extend>@L39:fn:", "Point(At(bb1[10]))", 1,
        "extend receives Some(…).", "extend receives Some(…).");
}

#[test]
fn source_arguments_capture() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "shapes/cxrt1_p21_scan_state");
    assert_input(&rows, "Move", "prefix>scan@L5:arrow:", "Point(At(bb2[2]))", 1,
        "Move from prefix to argument 1 of scan.", "Move from prefix to argument 1 of scan.");
}

#[test]
fn source_arguments_generic_iterable() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "shapes/cxrt1_p23_vec_splice");
    assert_input(&rows, "Move", "replacement>splice@L6:arrow:", "Point(At(bb12[8]))", 2,
        "Move from replacement to argument 2 of splice.",
        "Move from replacement to argument 2 of splice.");
}

#[test]
fn source_arguments_two_results() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "shapes/cxrt1_p25_btree_split_append");
    for (mark, at) in [
        ("insert>(temporary)@L6:fn:", "Edge(bb1[5], bb2[0])"),
        ("insert>(temporary_2)@L7:fn:", "Edge(bb4[5], bb5[0])"),
    ] {
        assert_input(&rows, "Relay", mark, at, 2,
            "The result of String::from moves to argument 2 of insert.",
            "Move from String::from’s result to argument 2 of insert.");
    }
}

#[test]
fn source_arguments_receiver_without_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "iflet_call_value_borrow_row_1548");
    let end = rows.iter().find(|p| p["mark"].as_str().is_some_and(|s| s.starts_with("x@L46:dot:"))
        && p["witness"]=="Edge(bb3[5], bb9[0])" && p["fact"]["kind"]=="End"
        && p["fact"]["link"]["prepared"]["callee"]=="trim").unwrap();
    assert_eq!(end["arm"], "bb3[5] -> bb9[0]");
    assert_eq!(end["explain"], "When Rust matches None, the immutable reborrow of *x (u) used to prepare the receiver of trim ends here.");
    assert_eq!(end["brief"], "When Rust matches None, the immutable reborrow of *x (u) for the receiver of trim ends.");
    assert_eq!(end["input"]["receiver"], true);
}

fn check_try_outcomes(
    fixture: &str,
    dot: &str,
    name: &str,
    call: &str,
    continued: &str,
    residual: &str,
) {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), fixture);
    let copied = format!("When {name} succeeds, ");
    let returned = format!("When {name} fails, ");
    for (kind, prefix, full, short, edge) in [
        (
            "Copy",
            &copied,
            "this copies the success value from ?.",
            "copy from the success value from ?.",
            continued,
        ),
        (
            "Result",
            &returned,
            "? returns None to the caller.",
            "? returns None.",
            residual,
        ),
    ] {
        let mut hits = rows.iter().filter(|r| {
            r["fact"]["kind"] == kind
                && r["mark"].as_str().is_some_and(|id| id.starts_with(dot))
                && r["arm"] == edge
        });
        let p = hits
            .next()
            .unwrap_or_else(|| panic!("missing {kind} at {dot} on {edge}"));
        assert!(hits.next().is_none());
        assert_eq!(p["explain"], format!("{prefix}{full}"));
        assert_eq!(p["brief"], format!("{prefix}{short}"));
        assert_eq!(p["cue"]["Question"]["call"], call);
        assert_eq!(p["cue"]["Question"]["success"], kind == "Copy");
    }
}

#[test]
fn question_path_after_returning_assign() {
    // bb16 calls Try::branch on the copy of o. bb20 reads the
    // Continue payload. bb19 leads to FromResidual in bb21.
    check_try_outcomes(
        "rv3_issues/1660_try_after_returning_assign",
        "o@L12:dot:",
        "o?",
        "bb16[6]",
        "bb17[3] -> bb20[0]",
        "bb17[3] -> bb19[0]",
    );
}

#[test]
fn question_path_after_short_circuit() {
    // bb1 can skip o? entirely. Both continuations test p at bb17.
    check_try_outcomes(
        "rv3_issues/1724_try_in_if_cond_assign_in_body",
        "p@L3:dot:",
        "p?",
        "bb16[7]",
        "bb17[3] -> bb20[0]",
        "bb17[3] -> bb19[0]",
    );
}

#[test]
fn question_path_in_call_argument() {
    // The match of Some(0) can return first. At bb18 the
    // operand of black_box is the later, distinct use of value.
    check_try_outcomes(
        "known_bugs/1660_try_after_diverging_assignment",
        "value@L27:dot:",
        "value?",
        "bb18[7]",
        "bb19[3] -> bb22[0]",
        "bb19[3] -> bb21[0]",
    );
}

#[test]
fn question_path_repeated_spelling() {
    // Three b? expressions. Only the L19 one is in the let-else,
    // bb53 -> bb54. The earlier switches are in bb16 and bb40.
    check_try_outcomes(
        "known_bugs/1724_try_if_condition",
        "b@L19:dot:",
        "b? on L19",
        "bb53[5]",
        "bb54[3] -> bb57[0]",
        "bb54[3] -> bb56[0]",
    );
}

#[test]
fn question_path_guarded_drop() {
    // The other returns are gone by bb16, but s can still lack
    // a value. Both drop sites must keep the conditional wording.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1660_try_after_diverging_assignment");
    for (edge, at, outcome) in [
        ("bb17[3] -> bb20[0]", "Point(At(bb20[7]))", "succeeds"),
        ("bb17[3] -> bb19[0]", "Point(At(bb24[0]))", "fails"),
    ] {
        let p = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Drop"
                    && r["arm"] == edge
                    && r["witness"] == at
                    && r["mark"].as_str().unwrap().starts_with("s@")
            })
            .unwrap();
        assert_eq!(
            p["explain"],
            format!(
                "When o? {outcome}, Rust checks a drop flag and drops s only if it still holds a value."
            )
        );
        assert_eq!(
            p["brief"],
            format!("When o? {outcome}, s dropped if initialized.")
        );
    }
}

#[test]
fn question_path_three_operands_same_row() {
    // a? -> b? -> c? at bb5, bb11, bb21. bb18 replaces text
    // before c? is tested. bb31 drops text after the residual.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1736_try_call_arguments");
    for (at, edge, label) in [
        ("Point(At(bb29[10]))", "bb21[3] -> bb24[0]", "After three ? operations succeed, "),
        (
            "Point(At(bb31[0]))",
            "bb21[3] -> bb23[0]",
            "When two ? operations succeed and the next fails, ",
        ),
    ] {
        let p = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Drop"
                    && r["witness"] == at
                    && r["arm"] == edge
                    && r["mark"].as_str().unwrap().starts_with("text@")
            })
            .unwrap();
        assert_eq!(
            p["explain"],
            format!("{label}text goes out of scope. Its resource is dropped.")
        );
        assert_eq!(
            p["brief"],
            format!("{label}text goes out of scope. Resource dropped.")
        );
        assert_eq!(p["cue"]["All"].as_array().unwrap().len(), 3);
    }
}

#[test]
fn question_path_projected_fourth_operand() {
    // bb2, bb10, bb16 take Continue. bb24 -> bb26 reaches
    // FromResidual and the bb35 drop of nested_copy.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1699_try_projected_place");
    let p = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Drop"
                && r["mark"] == "nested_copy@L46:dot:exit_path_drop"
                && r["arm"] == "bb24[3] -> bb26[0]"
        })
        .unwrap();
    assert_eq!(
        p["explain"],
        "When three ? operations succeed and the next fails, nested_copy goes out of scope. Its resource is dropped."
    );
    assert_eq!(
        p["brief"],
        "When three ? operations succeed and the next fails, nested_copy goes out of scope. Resource dropped."
    );
    let q = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Drop"
                && r["mark"].as_str().unwrap().starts_with("nested_copy@L47:")
                && r["arm"] == "bb24[3] -> bb27[0]"
        })
        .unwrap();
    assert_eq!(
        q["explain"],
        "After four ? operations succeed, nested_copy goes out of scope. Its resource is dropped."
    );
    assert_eq!(
        q["brief"],
        "After four ? operations succeed, nested_copy goes out of scope. Resource dropped."
    );
}

#[test]
fn question_path_fifth_success() {
    // bb2, bb16, bb26, bb40, bb63. bb54 is on the let-else
    // error path after the last test and cannot reach bb66.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "known_bugs/1724_try_if_condition");
    let p = rows
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "Copy"
                && r["mark"].as_str().unwrap().starts_with("a@L19:dot:")
                && r["arm"] == "bb63[3] -> bb66[0]"
        })
        .unwrap();
    assert_eq!(
        p["explain"],
        "After five ? operations succeed, this copies the success value from ?."
    );
    assert_eq!(
        p["brief"],
        "After five ? operations succeed, copy from the success value from ?."
    );
    let tests = p["cue"]["All"]
        .as_array()
        .unwrap()
        .iter()
        .map(|term| term[0].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        tests,
        ["bb2[3]", "bb16[3]", "bb26[3]", "bb40[3]", "bb63[3]"]
    );
}

#[test]
fn question_path_destructuring_waits_for_both_successes() {
    // bb4[2] moves the first payload into _9. None at bb8
    // drops _9 at bb13 without replacing either binding. Only
    // bb11 can reach _1 = move _25 and _2 = move _26.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "both",
        r#"struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn replace_both(mut a: Guard, mut b: Guard, oa: Option<Guard>, ob: Option<Guard>) -> Option<(Guard, Guard)> {
    (a, b) = (oa?, ob?);
    Some((a, b))
}
fn main() {
    let _ = replace_both(Guard(1), Guard(2), Some(Guard(3)), None);
}"#,
        true,
    );
    let rows = data["records"].as_array().unwrap();
    for (binding, extraction, written) in [
        ("a", "Point(At(bb4[2]))", "bb20[0]"),
        ("b", "Point(At(bb11[2]))", "bb23[0]"),
    ] {
        let p = rows
            .iter()
            .find(|r| {
                r["fact"]["kind"] == "Handoff"
                    && r["mark"]
                        .as_str()
                        .unwrap()
                        .starts_with(&format!("{binding}@L6:dot:"))
                    && r["witness"] == extraction
            })
            .unwrap();
        assert_eq!(
            p["explain"],
            format!(
                "After two ? operations succeed, this assignment moves the success value from ? to {binding}."
            )
        );
        assert_eq!(
            p["brief"],
            format!("After two ? operations succeed, move the success value from ? to {binding}.")
        );
        assert_eq!(p["arm"], "bb8[3] -> bb11[0]");
        assert_eq!(p["route"].as_array().unwrap().last().unwrap(), written);
    }
    let first = rows
        .iter()
        .find(|r| r["fact"]["kind"] == "Consumed" && r["witness"] == "Point(At(bb4[2]))")
        .unwrap();
    assert_eq!(first["arm"], "bb1[3] -> bb4[0]");
    assert_eq!(
        first["explain"],
        "When ? succeeds, the value extracted by ? moves, leaving its old location empty."
    );
}

#[test]
fn question_path_repeated_with_hidden_source() {
    // The spans of Try::branch in bb10 and bb14 start on physical
    // lines 4 and 5. The first line is absent from the code panel.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "line",
        r#"const HIDDEN: usize = 0; // rustviz: hide
fn run(c: bool, o: Option<u8>, p: Option<u8>) -> Option<u8> {
    if c && o? > 0 { return Some(0); }
    let _x = p?;
    p?;
    Some(1)
}
fn main() {}
"#,
        true,
    );
    let rows = data["records"].as_array().unwrap();
    for (line, switch) in [(3, "bb11[3]"), (4, "bb17[3]")] {
        for (kind, result, words, brief) in [
            (
                "Copy",
                "succeeds",
                "this copies the success value from ?.",
                "copy from the success value from ?.",
            ),
            (
                "Result",
                "fails",
                "? returns None to the caller.",
                "? returns None.",
            ),
        ] {
            let p = rows
                .iter()
                .find(|r| {
                    r["fact"]["kind"] == kind
                        && r["mark"]
                            .as_str()
                            .unwrap()
                            .starts_with(&format!("p@L{line}:dot:"))
                        && r["arm"].as_str().is_some_and(|s| s.starts_with(switch))
                })
                .unwrap();
            let label = format!("When p? on L{line} {result}, ");
            assert_eq!(p["explain"], format!("{label}{words}"));
            assert_eq!(p["brief"], format!("{label}{brief}"));
        }
    }
}

#[test]
fn question_path_one_residual_heading() {
    // bb4 -> bb6 leads to a single FromResidual in bb8, L4.
    // The match already moved tp.0 and only a Copy i32 remains.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "retires",
        r#"fn run(tp: (String, i32), o: Option<String>) -> Option<usize> {
    match tp {
        (x, 1) => {
            let s = o?;
        }
        (x2, _) => {}
    }
    Some(0)
}
fn main() {}
"#,
        true,
    );
    let p = data["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| {
            r["fact"]["kind"] == "NoPayload"
                && r["mark"] == "tp@L9:dot:owner_go_out_of_scope"
                && r["arm"] == "bb4[3] -> bb6[0]"
        })
        .unwrap();
    assert_eq!(
        p["explain"],
        "When o? returns early on L4, tp goes out of scope. Nothing is left to drop."
    );
    assert_eq!(
        p["brief"],
        "When o? returns early on L4, tp leaves scope. Nothing dropped."
    );
}

fn check_try_operand_label(data: &Value, call: &str, edge: &str, written: &str) {
    let p = data["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mark"] == call && r["fact"]["kind"] == "Result" && r["arm"] == edge)
        .unwrap();
    assert_eq!(
        p["explain"],
        format!("When {written} fails, ? returns None to the caller.")
    );
    assert_eq!(p["brief"], format!("When {written} fails, ? returns None."));
}

#[test]
fn question_path_call_on_borrowed_value() {
    // bb19 uses len_opt's Option. bb20 -> bb22 reaches bb24.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(
        dir.path(),
        "edition2024/progen_1906_2711_42_oracle_borrowed",
        true,
    );
    check_try_operand_label(
        &data,
        "len_opt>n2@L28:fn:copy",
        "bb20[3] -> bb22[0]",
        "len_opt(&x3)?",
    );
}

#[test]
fn question_path_nested_argument_separator() {
    // bb10 tests the outer Option, bb11 -> bb13 reaches bb15.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(
        dir.path(),
        "edition2024/progen_1906_2711_remaining_02",
        true,
    );
    check_try_operand_label(
        &data,
        "len_opt>n@L19:fn:copy",
        "bb11[3] -> bb13[0]",
        "len_opt(longest(&s, &s2))?",
    );
}

#[test]
fn question_path_parsed_operand() {
    // bb11 tests ok's result. bb12 -> bb14 reaches bb16.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "parsed",
        r#"// combo: try_op + or_pat: propagating None via ? inside an or-pattern arm drops both the bound payload and any un-bound sibling from the matched variant
fn parse_either(pair: (Option<String>, Option<String>)) -> Option<usize> {
    match pair {
        (Some(s), None) | (None, Some(s)) => {
            let n = s.parse::<usize>().ok()?;
            Some(n)
        }
        _ => None,
    }
}

fn main() {
    let _ = parse_either((None, Some(String::from("12"))));
}
"#,
        true,
    );
    check_try_operand_label(
        &data,
        "ok>n@L5:fn:copy",
        "bb12[3] -> bb14[0]",
        r#"s.parse::<usize>().ok()?"#,
    );
}

#[test]
fn question_path_quoted_operand() {
    // bb5 tests maybe's result. bb6 -> bb8 reaches bb10.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "quoted",
        r#"fn maybe(x: String) -> Option<String> { Some(x) }
fn run(c: bool, d: bool) -> Option<usize> {
    if c && d { return None; }
    let name = maybe(String::from("hi"))?;
    Some(name.len())
}
fn main() {}
"#,
        true,
    );
    check_try_operand_label(
        &data,
        "maybe>name@L4:fn:move",
        "bb6[3] -> bb8[0]",
        r#"maybe(String::from("hi"))?"#,
    );
}

fn check_question_join(expected: &[(&str, &str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "join",
        r#"fn run(o: Option<String>, a: bool, b: bool) -> Option<usize> {
    if a && let Some(x) = &o && x.len() > 1 {
        let s = o?;
        let n = if b { s.len() } else { 0 };
    }
    Some(1)
}
fn main() {}
"#,
        true,
    );
    for &(at, edge, prefix) in expected {
        let mut rows = data["records"].as_array().unwrap().iter().filter(|r| {
            r["mark"] == "x@L5:dot:ref_go_out_of_scope"
                && r["fact"]["kind"] == "StorageEnd"
                && r["witness"] == at
        });
        let p = rows.next().unwrap();
        assert!(rows.next().is_none());
        assert_eq!(p["arm"], edge);
        assert_eq!(p["explain"], format!("{prefix}x goes out of scope."));
        assert_eq!(p["brief"], format!("{prefix}x leaves scope."));
    }
}

#[test]
fn question_path_after_inner_join() {
    // bb14 and bb16 both lead to bb17, then bb18. Only
    // Continue at bb6 can reach either side of that diamond.
    check_question_join(&[
        (
            "Point(At(bb18[1]))",
            "bb6[3] -> bb9[0]",
            "When o? succeeds, ",
        ),
        (
            "Point(At(bb23[2]))",
            "bb6[3] -> bb8[0]",
            "When o? returns early on L3, ",
        ),
    ]);
}

#[test]
fn question_path_short_circuit_skips_try() {
    // _9 is the result of Gt. Its zero leg skips Try::branch
    // and reaches a different StorageDead(_8).
    check_question_join(&[(
        "Point(At(bb19[1]))",
        "bb4[2] -> bb19[0]",
        "When (x.len() > 1) evaluates to false, ",
    )]);
}

#[test]
fn question_path_short_circuit_guard_keeps_both_tests() {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "guard",
        r#"enum Score {
    Points(u32, String),
    Forfeit,
}

fn classify(score: Score, bonus: bool) -> String {
    match score {
        Score::Points(p, tag) if bonus && p >= 50 => tag,
        Score::Points(50..=100, tag) => tag,
        Score::Points(_, tag) => tag,
        Score::Forfeit => String::from("none"),
    }
}

fn main() {}
"#,
        true,
    );
    // Only bonus=true reaches bb11. At bb11 the failed Ge
    // releases the guard loan, success moves the field in bb12.
    let rows = data["records"].as_array().unwrap();
    for key in ["explain", "brief"] {
        assert!(rows.iter().any(|r| r["fact"]["kind"] == "Move"
            && r["mark"] == "score>tag@L8:arrow:move"
            && r["witness"] == "Point(At(bb12[9]))"
            && r[key] == "When bonus is true and p >= 50, move from the second field of Points(…) in score to tag."));
        assert!(rows.iter().any(|r| r["fact"]["kind"] == "End"
            && r["witness"] == "Edge(bb11[5], bb13[0])"
            && r[key].as_str().is_some_and(|s| s.starts_with(
                "When bonus is true and (p >= 50) is false, the immutable borrow of the first field of Points(…) in score ends"
            ))));
    }
}

#[test]
fn question_path_scope_names_the_written_return() {
    // bb1 tests the bool returned into _5 by the call at bb0[11].
    // Nonzero selects bb2 on line 5, bypassing the closure call.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "identity_closure");
    for (slot, name) in [(3, "x"), (4, "b")] {
        let at = format!("Point(At(bb2[{slot}]))");
        let r = rows.iter().find(|r| r["witness"] == at && r["fact"]["kind"] == "StorageEnd").unwrap();
        assert_eq!(r["explain"],format!("When std::hint::black_box(false) is true, {name} goes out of scope on return at L5."));
        assert_eq!(r["brief"],format!("When std::hint::black_box(false) is true, {name} leaves scope on return at L5."));
    }
}

// StorageDead has a one-byte span on the final brace. The preceding
// result assignment can cover the whole block, or just a tail call.
// Match the compiler slot as well as the name across shadowing.
fn check_lexical_end(
    fixture: &str,
    cases: &[(u32, u32, &str, &str, &str)],
) {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), fixture);
    for &(body, local, point, mark, name) in cases {
        let mut found = rows.iter().filter(|r| {
            r["body"] == body
                && r["fact"]["kind"] == "StorageEnd"
                && r["fact"]["place"]["id"]["local"] == local
                && r["witness"] == point
        });
        let r = found.next().unwrap_or_else(|| panic!("{fixture} _{local} at {point}"));
        assert!(found.next().is_none());
        assert_eq!(r["mark"], mark);
        for (key, action) in [("explain", "goes out of scope"), ("brief", "leaves scope")] {
            assert!(r[key].as_str().unwrap().ends_with(&format!("{name} {action}.")));
        }
    }
}

#[test]
fn lexical_unit_shadowed_branches() {
    check_lexical_end("stored_borrow_end_in_arms_997", &[
        (10, 28, "Point(At(bb17[8]))", "n@b10_p1@L52:dot:owner_go_out_of_scope", "n"),
        (10, 48, "Point(At(bb22[7]))", "n@b10_p1@L55:dot:owner_go_out_of_scope", "n"),
        (12, 13, "Point(At(bb12[8]))", "n@b12_p2@L83:dot:owner_go_out_of_scope", "n"),
        (12, 33, "Point(At(bb17[7]))", "n@b12_p2@L86:dot:owner_go_out_of_scope", "n"),
    ]);
}

#[test]
fn lexical_unit_match_arm() {
    check_lexical_end("arm_local_ref_caller_end_1502", &[
        (3, 9, "Point(At(bb6[7]))", "x@b3_p0@L11:dot:ref_go_out_of_scope", "x"),
    ]);
}

#[test]
fn lexical_unit_shared_column() {
    check_lexical_end("shared_column_let_new_binding", &[
        (6, 17, "Point(At(bb7[7]))", "k@L21:dot:owner_go_out_of_scope", "k"),
        (7, 18, "Point(At(bb8[7]))", "r@L35:dot:ref_go_out_of_scope", "r"),
    ]);
}

#[test]
fn lexical_unit_two_reference_bindings() {
    check_lexical_end("typed_loan_holders", &[
        (15, 4, "Point(At(bb4[7]))", "holder@L15:dot:ref_go_out_of_scope", "holder"),
        (15, 17, "Point(At(bb8[7]))", "holder@L18:dot:ref_go_out_of_scope", "holder"),
    ]);
}

#[test]
fn lexical_unit_chain_binding() {
    check_lexical_end("edition2024/chain_assigns_ref_603", &[
        (3, 6, "Point(At(bb9[7]))", "_n@L8:dot:owner_go_out_of_scope", "_n"),
        (3, 6, "Point(At(bb10[0]))", "_n@L8:dot:owner_go_out_of_scope", "_n"),
    ]);
}

#[test]
fn lexical_unit_common_chain_end() {
    // Either outcome of the second test ends this same binding.
    check_lexical_end("edition2024/box_contents_moved_by_chain_940", &[
        (3, 60, "Union([Point(At(bb53[5])), Point(At(bb55[0]))])",
            "x@L28:dot:owner_go_out_of_scope", "x"),
    ]);
}

// Both exits land on the same brace. Only the call's false
// result reaches bb15. bb16 is the failed comparison, not
// the test with the same spelling in the else branch.
fn check_result_condition(edge: &str, row: &str, prefix: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(
        dir.path(),
        "fall",
        r#"fn run(v: &[String]) {
    let Some(x) = v.first() else { return };
    if let Some(y) = v.first() && v.len() > 1 {
        if x.is_empty() { return; }
        println!("{}", y);
    } else {
        if v.len() > 1 { println!("{}", x); }
    }
}
fn main() {}
"#,
        true,
    );
    let mut found = data["records"].as_array().unwrap().iter().filter(|r| {
        r["witness"] == row && r["fact"]["kind"] == "StorageEnd"
            && r["fact"]["place"]["id"]["local"] == 10
    });
    let end = found.next().unwrap();
    assert!(found.next().is_none());
    assert_eq!(end["mark"], "y@L6:dot:ref_go_out_of_scope");
    assert_eq!(end["arm"], edge);
    assert_eq!(end["explain"], format!("{prefix}y goes out of scope."));
    assert_eq!(end["brief"], format!("{prefix}y leaves scope."));
}

#[test]
fn result_condition_fallthrough_call() {
    check_result_condition("bb10[0] -> bb12[0]", "Point(At(bb15[7]))",
        "When x.is_empty() returns false, ");
}

#[test]
fn result_condition_repeated_comparison() {
    check_result_condition("bb8[2] -> bb16[0]", "Point(At(bb16[1]))",
        "When (v.len() > 1) on L3 evaluates to false, ");
}

#[test]
fn result_condition_later_test_in_chain() {
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/if_let_chain_else_write_through");
    // _5 is bound on the first Some. Either the None leg of
    // bb4 or the false leg of bb6 takes it to bb10.
    let cases = [
        // bb2 takes discriminant(_1), bb4 discriminant((*_6))
        // after _6 = &mut _2. Both Some edges lead to bb6.
        ("Point(At(bb8[5]))", "When o and y match Some and n > 0, "),
        ("Point(At(bb10[1]))", "When the first Some matches but a later test fails, "),
    ];
    for (point, heading) in cases {
        let r = rows.iter().find(|r| r["body"] == 4 && r["witness"] == point
            && r["fact"]["kind"] == "StorageEnd" && r["fact"]["place"]["id"]["local"] == 5).unwrap();
        assert_eq!(r["mark"], "n@b4_p1@L20:dot:owner_go_out_of_scope");
        assert_eq!(r["explain"], format!("{heading}n goes out of scope."));
        assert_eq!(r["brief"], format!("{heading}n leaves scope."));
    }
}

fn pass_words<'a>(data: &'a Value, target: &str, kind: &str, at: &str, heading: &str) -> &'a Value {
    let rows = data["records"].as_array().unwrap();
    let proof = rows.iter().find(|r| {
        r["mark"].as_str().is_some_and(|name| name.starts_with(target))
            && r["fact"]["kind"] == kind && r["witness"] == at
    }).unwrap_or_else(|| panic!("missing {kind} on {target} at {at}"));
    for style in ["explain", "brief"] {
        assert!(proof[style].as_str().unwrap().starts_with(heading), "{target} {style} {proof}");
    }
    proof
}

fn pass_example(name: &str, source: &str) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_source(dir.path(), name, source, true);
    for item in data["unproved"].as_array().unwrap() {
        assert!(!item["reason"].as_str().is_some_and(|r| r.starts_with("recheck:")), "{item}");
    }
    data
}

#[test]
fn pass_detail_iterator_loan_with_a_long_condition() {
    // bb23 borrows _29 in _28, then next moves _28. The return edge
    // ends that borrow before unwrap moves _27 and stores in m (_26).
    let dir = tempfile::tempdir().unwrap();
    let (svg, data) = render_source(dir.path(), "conditional_iterator", r#"fn take(v: Vec<String>, s: &String) {
    for _ in 0..2 {
        if let Some(x) = v.first() && s.is_empty() {
            let mut v2 = vec![String::from("rust"), String::from("ab")];
            let m = v2.iter_mut().next().unwrap();
        }
    }
}"#, true);
    let id = "unwrap>m@L5:arrow:move";
    let words = "On each pass where matching Some and s.is_empty() is true, next borrows IterMut mutably until returning. Move next’s result into unwrap for m’s mutable reference.";
    let proof = pass_words(&data, id, "Result", "Edge(bb24[1], bb25[0])", words);
    for style in ["explain", "brief"] {
        assert_eq!(proof[style], words);
    }
    let doc = Document::parse(&svg).unwrap();
    let arrow = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        assert_eq!(arrow.attribute(attr), Some(words));
    }
}

#[test]
fn selected_arm_integer_path_after_the_match() {
    // bb2 -> bb4 takes the zero leg. Both the formatting borrow
    // bb6[7] and StorageDead(_1) in bb10 are past the match on L13.
    check("diverging_call_arm", &[
        ("s@L14:call:pass_by_static_reference",
         "When 0 matches, println! borrows s immutably for formatting.",
         "When 0 matches, println! borrows s immutably."),
        ("n@L15:dot:owner_go_out_of_scope",
         "When 0 matches, n goes out of scope.",
         "When 0 matches, n leaves scope."),
    ], &["In the 0 arm, println! borrows s", "In the 0 arm, n goes out of scope."]);
}

#[test]
fn selected_arm_empty_variant_followed_by_a_call() {
    // Only the None edge reaches bb4[3]. The written arm is empty.
    check("exit_arm_local_return", &[
        ("t@L13:call:pass_by_static_reference",
         "When Rust matches None, len borrows t immutably.",
         "When Rust matches None, immutable borrow of t for len."),
        ("t@L14:dot:owner_go_out_of_scope",
         "When Rust matches None, t goes out of scope. Its resource is dropped.",
         "When Rust matches None, t goes out of scope. Resource dropped."),
    ], &["In the None arm, len borrows t", "In the None arm, t goes out of scope."]);
}

#[test]
fn selected_arm_failed_if_let_cleanup_on_the_then_brace() {
    // _4's discriminant chooses bb7 and then bb8. Temporary _6 is
    // destroyed at the boundary, before the else body starts running.
    check("if_let_scrutinee_move", &[
        ("(temporary)@L10:dot:temporary_drop",
         "When Rust matches None, Rust drops this temporary here.",
         "When Rust matches None, this temporary dropped."),
    ], &["In the None arm, Rust drops this temporary here."]);
}

#[test]
fn pass_path_current_values() {
    // bb5 and bb7 compare copies of _1 before bb11 increments it.
    // On the two other paths we instead reach the drop in bb17.
    let data = pass_example("two_exits", r#"fn main() {
    let mut i = 0;
    let owner = String::from("o");
    while i < 10 {
        let t = String::from("t");
        if i == 2 { break; }
        if i == 4 { drop(owner); break; }
        i += 1;
        println!("{}", t);
    }
}"#);
    let prefix = "On each pass where i starts at neither 2 nor 4, ";
    let store = pass_words(&data, "i@L8:dot:", "Store", "Point(At(bb11[0]))", prefix);
    assert_eq!(store["arm"], "bb7[9] -> bb9[0]");
    assert_eq!(store["cue"]["All"].as_array().unwrap().len(), 3);
    pass_words(&data, "t@L9:call:", "Borrow", "Point(At(bb11[6]))", prefix);
    pass_words(&data, "t@L9:dot:", "End", "Edge(bb13[4], bb14[0])", prefix);
    check_loop_drop(&data, "t@L10:dot:", "bb14[7]", "t", prefix);

    // Moving the increment between the tests makes the same claim false.
    let changed = pass_example("two_values", r#"fn main() {
    let mut i = 0;
    let owner = String::from("o");
    while i < 10 {
        let t = String::from("t");
        if i == 2 { break; }
        i += 1;
        if i == 4 { drop(owner); break; }
        i += 1;
        println!("{}", t);
    }
}"#);
    for style in ["explain", "brief"] {
        assert!(!changed["records"].as_array().unwrap().iter().any(|r|
            r[style].as_str().unwrap().contains("starts at neither")));
    }
}

#[test]
fn pass_path_after_join() {
    // Both bb15 and bb16 enter bb17. The replacement runs even if
    // the first assignment within the loop does not.
    let data = pass_example("assign_on_each_pass", r#"fn main() {
    let mut s = String::from("a");
    for i in 0..3 {
        if i == 1 {
            drop(s);
            s = String::from("b");
        }
        s = String::from("c");
    }
    println!("{}", s);
}"#);
    let handoff = pass_words(&data, "s@L8:dot:", "Handoff", "Point(At(bb19[0]))", "On each pass, ");
    assert_eq!(handoff["explain"], "On each pass, s receives the result of String::from.");
    assert_eq!(handoff["cue"]["Frontier"]["edges"], json!([["bb5[3]", "bb8[0]"]]));
}

#[test]
fn pass_path_skip_before_join() {
    // bb8 compares n with 2. Its true leg continues immediately.
    // Only the other edge reaches both sides of the second if.
    let data = pass_example("skip_one_pass", r#"fn main() {
    let mut s = String::from("a");
    for n in 0..4 {
        if n == 2 { continue; }
        if n == 1 {
            drop(s);
            s = String::from("b");
        }
        s = String::from("c");
    }
    println!("{s}");
}"#);
    let handoff = pass_words(&data, "s@L9:dot:", "Handoff", "Point(At(bb21[0]))",
        "On each pass where (n == 2) is false, ");
    assert_eq!(handoff["cue"]["Frontier"]["edges"], json!([["bb8[7]", "bb11[0]"]]));
}

#[test]
fn pass_path_macro_in_fallback_arm() {
    // The switch on _13 has values 3 and 6. Its otherwise successor
    // alone evaluates the formatting arguments and their borrow.
    let data = pass_example("format_in_match", r#"fn main() {
    let mut out = Vec::new();
    for n in 0..8 {
        let s = n.to_string();
        match n {
            3 => out.push(s),
            6 => break,
            _ => println!("{}", s),
        }
    }
    println!("{}", out.len());
}"#);
    let label = "In the _ arm, ";
    let borrow = pass_words(&data, "s@L8:call:", "Borrow", "Point(At(bb11[4]))", label);
    assert_eq!(borrow["arm"], "bb10[3] -> bb11[0]");
    pass_words(&data, "s@L8:dot:", "End", "Edge(bb18[4], bb19[0])", label);
    assert!(data["records"].as_array().unwrap().iter().any(|r| r["mark"]=="s@L6:dot:move"
        && r["explain"].as_str().unwrap().starts_with("On each pass where n == 3, ")));
}

#[test]
fn pass_path_while_let_with_continue() {
    // bb13 -> bb22 and bb15 -> bb21 lead to bb26. Only bb16
    // moves _12 to _21. Its StorageDead is at bb31, on continue.
    let data = pass_example("keep_first", r#"fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    let mut kept = None;
    while let Some(s) = v.pop() {
        if s.len() == 1 && kept.is_none() {
            kept = Some(s);
            continue;
        }
        println!("{}", s);
    }
    println!("{:?}", kept);
}"#);
    let yes = "When matching Some and s.len() == 1 and kept.is_none(), ";
    pass_words(&data, "s@L6:dot:", "Consumed", "Point(At(bb16[3]))", yes);
    pass_words(&data, "kept@L6:dot:", "Drop", "Point(At(bb17[1]))", yes);
    check_jump_end(&data, "s", 7, "bb31[0]", yes);
    check_loop_drop(&data, "s@L10:dot:", "bb26[7]", "s",
        "When (s.len() == 1) is false or kept.is_none() returns false, ");
}

#[test]
fn pass_path_for_with_continue() {
    // In the for desugaring the drain item's two separate ends
    // go through bb34 (already moved) or bb30 (still initialized).
    let data = pass_example("keep_from_drain", r#"fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    let mut saved = None;
    for s in v.drain(..) {
        if s.len() == 1 && saved.is_none() {
            saved = Some(s);
            continue;
        }
        println!("{}", s);
    }
    println!("{saved:?}");
}"#);
    let yes = "On each pass where s.len() == 1 and saved.is_none() is true, ";
    pass_words(&data, "s@L6:dot:", "Consumed", "Point(At(bb20[3]))", yes);
    check_jump_end(&data, "s", 7, "bb34[0]", yes);
    check_loop_drop(&data, "s@L10:dot:", "bb30[7]", "s",
        "When (s.len() == 1) is false or saved.is_none() returns false, ");
}

#[test]
fn pass_path_else_continues() {
    // When keep is true the call in bb6 never runs. When false,
    // bb7 selects the continue on the zero edge into bb13.
    let data = pass_example("or_condition", r#"fn take(v: &mut Vec<String>, keep: bool) {
    while let Some(s) = v.pop() {
        if keep || s.is_empty() {
            println!("{}", s);
        } else {
            drop(s);
            continue;
        }
        println!("{}", s.len());
    }
}
fn main() {}"#);
    check_jump_end(&data, "s", 7, "bb23[0]", "When Some matches but keep and s.is_empty() are false, ");
    check_loop_drop(&data, "s@L10:dot:", "bb18[8]", "s",
        "When keep is true or s.is_empty() returns true, ");
}

#[test]
fn pass_path_later_iterator() {
    // bb26 reads the third Option. Its call is on physical line 10,
    // shown as line 9. Distinguish the item's lifetime from the array.
    let data = pass_example("third_iterator", r#"const OMIT: usize = 1; // rustviz: hide
fn main() {
    let a = [1, 2];
    for first in &a {
        println!("{first}");
    }
    for second in &a {
        println!("{second}");
    }
    for last in &a {
        println!("{last}");
    }
}"#);
    let yes = "When the loop on L9 gets an item, ";
    pass_words(&data, "last@L9:dot:", "Store", "Point(At(bb29[1]))", yes);
    check_jump_end(&data, "last", 11, "bb33[7]", yes);
    check_jump_end(&data, "a", 12, "bb30[6]", "When the loop on L9 runs out of items, ");
    let same = pass_example("same_row", r#"fn main() {
    let a = [1, 2];
    for first in &a { println!("{first}"); }
    for second in &a { println!("{second}"); } for last in &a { println!("{last}"); }
}"#);
    for r in same["records"].as_array().unwrap() {
        for s in ["explain", "brief"] {
            assert!(!r[s].as_str().unwrap().contains("the loop on L4"));
        }
    }
}

#[test]
fn pass_path_later_test_keeps_joint_end() {
    // The same reference ends on both legs of is_empty. Naming
    // just the shorter heading had split the common end in two.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "edition2024/let_chain_use_before_end_1424");
    // In the first chain c can bypass the binding before is_empty.
    for (name, row, a, b, heading) in [
        ("_y4", 33, "bb13[2]", "bb14[1]", "If _y4 is bound, "),
        ("_y5", 44, "bb18[5]", "bb19[1]", ""),
    ] {
        let prefix = format!("{name}@L{row}:dot:");
        let ends = rows.iter().filter(|r| r["mark"].as_str().unwrap().starts_with(&prefix)
            && r["fact"]["kind"]=="StorageEnd").collect::<Vec<_>>();
        assert_eq!(ends.len(),1);
        assert_eq!(ends[0]["witness"],format!("Union([Point(At({a})), Point(At({b}))])"));
        assert_eq!(ends[0]["explain"],format!("{heading}{name} goes out of scope."));
        assert_eq!(ends[0]["brief"],format!("{heading}{name} leaves scope."));
    }
}

#[test]
fn selected_arm_call_beyond_match() {
    // mixed takes or returns m on 0 and 1. Only bb9 -> bb10
    // reaches bb17, but the format argument is outside all arms.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(dir.path(), "join_after_early_exit", false);
    let prefix = "When the _ arm runs, ";
    let borrow = pass_words(&data, "m@L54:call:", "Borrow", "Point(At(bb17[8]))", prefix);
    assert_eq!(borrow["arm"], "bb9[3] -> bb10[0]");
    assert_eq!(borrow["explain"], "When the _ arm runs, println! borrows m immutably for formatting.");
    assert_eq!(borrow["brief"], "When the _ arm runs, println! borrows m immutably.");
    pass_words(&data, "m@L54:dot:", "End", "Edge(bb19[4], bb20[0])", prefix);
    check_loop_drop(&data, "m@L55:dot:", "bb20[7]", "m", prefix);
}

#[test]
fn selected_arm_move_beyond_match() {
    // The otherwise edge reaches the following expression on L15.
    // The move _18 = move _6 is not part of the wildcard body.
    let dir = tempfile::tempdir().unwrap();
    let (_, data) = render_with_census(dir.path(), "collection_drop_holds_exit", false);
    let item = pass_words(&data, "o>map_or@L15:arrow:", "Move", "Point(At(bb15[3]))", "When the _ arm runs, ");
    assert_eq!(item["arm"], "bb8[4] -> bb9[0]");
    for style in ["explain","brief"] {
        assert_eq!(item[style], "When the _ arm runs, move from o to map_or.");
    }
}

fn saved_receiver_case(file: &str, row: usize, block: usize, loan: u64) {
    // bb14 in #1621 and bb6 in nrfix2. reborrow q in [7], replace
    // it in [13], borrow through the new q in [17] and use len in
    // [18]. The normal successor receives the old saved receiver.
    let dir = tempfile::tempdir().unwrap();
    let (svg, data) = render_with_census(dir.path(), file, true);
    let mark = format!("q@L{row}:dot:");
    let previous = format!("Point(At(bb{block}[7]))");
    let reserve = pass_words(&data, &mark, "Reserve", &previous, "");
    assert_eq!(reserve["fact"]["loan"]["index"], loan);
    let long = "Rust reborrows a mutably for push before q changes. q.len() then borrows b immutably through q.";
    let short = "push uses a mutable reborrow of a. After q changes, q.len() borrows b immutably.";
    assert_eq!(reserve["explain"], long);
    assert_eq!(reserve["brief"], short);
    let old = pass_words(&data, &mark, "DirectLimit", &previous, "");
    assert_eq!(old["explain"], "The reborrow for push is the last direct use of the old reference in q.");
    assert_eq!(old["brief"], "Last direct use of the old reference in q for push.");
    let new = pass_words(&data, &mark, "LastUse", &format!("Point(At(bb{block}[17]))"), "");
    assert_eq!(new["explain"], "q.len() is the last direct use of the new reference in q.");
    assert_eq!(new["brief"], "Last direct use of the new reference in q by q.len().");
    let call = pass_words(&data, &mark, "Activate", &format!("Point(At(bb{}[1]))",block+1), "");
    assert_eq!(call["fact"]["loan"]["index"], loan);
    assert_eq!(call["fact"]["site"], "Saved");
    assert!(Document::parse(&svg).unwrap().descendants().any(|n|
        n.attribute("data-rv-id")==reserve["mark"].as_str()
        && n.attribute(replay::TEXT).is_some_and(|s|s.contains(long))
        && n.attribute(replay::BRIEF).is_some_and(|s|s.contains(short))));
    assert!(!svg.contains("q.len() can read *q because"));
    assert!(!svg.contains("q.len() reads *q before push"));
}

#[test]
fn saved_receiver_order_old_and_new() {
    saved_receiver_case("known_bugs/1621_two_phase_reborrow", 22, 14, 8);
}

#[test]
fn saved_receiver_order_repoint() {
    saved_receiver_case("nrfix2_twophase_repoint", 19, 6, 1);
}

#[test]
fn saved_receiver_order_unknown_owners() {
    // bb0[5] stores the reborrow in _6. bb0[9] changes p. len uses
    // the new reference in bb0[13]. bb1[1] moves _6 into push.
    let dir = tempfile::tempdir().unwrap();
    let src = include_str!("../../scripts/attachment-tests/proof_inputs.rs");
    let (svg, data) = render_source(dir.path(), "proof_inputs", src, true);
    let r = pass_words(&data, "p@L30:dot:", "Reserve", "Point(At(bb0[5]))", "");
    assert_eq!(r["explain"], "Rust reborrows through p mutably for push before p changes. p.len() borrows immutably through the new p.");
    assert_eq!(r["brief"], "Mutable reborrow for push before p changes. p.len() borrows immutably through the new p.");
    let last = pass_words(&data, "p@L30:dot:", "DirectLimit", "Point(At(bb0[5]))", "");
    assert_eq!(last["explain"], "The reborrow for push is the last direct use of the old reference in p.");
    assert_eq!(last["brief"], "Last direct use of the old reference in p for push.");
    // p is used again in let s = &p. No final direct read by len.
    assert!(!svg.contains("p.len() is the last direct use"));
    assert!(!svg.contains("p.len() can read *p because"));
}

fn checked_branch_borrow(file: &str, prefix: &str, at: &str, long: &str, short: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, data) = render_with_census(dir.path(), file, true);
    let a = pass_words(&data, prefix, "Access", at, "");
    assert!(a["fact"]["access"]["CheckedLoan"].is_object());
    assert_eq!(a["explain"], long);
    assert_eq!(a["brief"], short);
    let doc = Document::parse(&svg).unwrap();
    assert!(doc.descendants().any(|n| n.attribute("data-rv-id")==a["mark"].as_str()
        && n.attribute(replay::TEXT)==Some(long)
        && n.attribute(replay::BRIEF)==Some(short)));
}

#[test]
fn branch_borrow_subject_assignment() {
    // bb11[4] borrows s, [5] reborrows, [6] puts the result in r.
    checked_branch_borrow("fubatch4_cond_assign_ref_loop_slant", "s@L10:branch_line:", "Point(At(bb11[4]))",
        "When the assignment to r on L10 borrows s immutably, you can’t move it, change it or borrow it mutably until that borrow ends.",
        "During the immutable borrow of s for r on L10, you can’t move it, change it or borrow it mutably.");
}

#[test]
fn branch_borrow_subject_mutable_assignment() {
    checked_branch_borrow("edition2024/chain_assigns_mut_ref_603", "s@L6:branch_line:", "Point(At(bb4[5]))",
        "When the assignment to r on L6 borrows s mutably, you can’t use it directly until that borrow ends.",
        "During the mutable borrow of s for r on L6, you can’t use it directly.");
}

#[test]
fn branch_borrow_subject_does_not_impute_an_assignment_to_a_call() {
    checked_branch_borrow("edition2024/chain_assigns_call_ref_1068", "v@b4_p1@L10:branch_line:", "Point(At(bb8[7]))",
        "When Rust borrows v immutably on L10, you can’t move it, change it or borrow it mutably until that borrow ends.",
        "During the immutable borrow of v on L10, you can’t move it, change it or borrow it mutably.");
}

// The MIR guard borrow can share a source row and lender with two
// different drops of the loan. Only one pattern issues the reference.
fn guard_restriction(
    fixture:&str, inline:Option<&str>, id:&str, lane:&str,
    issue:&str, input:&str, binding:&str,
) {
    let dir=tempfile::tempdir().unwrap();
    for census in [false,true] {
        let (svg,side)=match inline {
            Some(src)=>render_source(dir.path(),fixture,src,census),
            None=>render_with_census(dir.path(),fixture,census),
        };
        let guard=side["records"].as_array().unwrap().iter().find(|p|{
            p["fact"]["usage"]["Guard"]["binding"]==binding &&
                p["fact"]["loan"]["issue"]==issue && p["mark"].as_str().unwrap().starts_with(id)
        }).unwrap_or_else(||panic!("{fixture} missing {binding} on {id}"));
        assert_eq!(guard["witness"],format!("Point(At({issue}))"));
        let doc=Document::parse(&svg).unwrap();
        for (attr,subject) in [
            (replay::TEXT,format!("guard’s immutable borrow of {input} for {binding} prevents reassignment.")),
            (replay::BRIEF,format!("guard borrows {input} immutably for {binding}, preventing reassignment.")),
        ] {
            let mut nodes=doc.descendants().filter(|n|
                n.attribute("data-rv-id").is_some_and(|mark|mark.starts_with(id)) &&
                n.attribute(attr).is_some_and(|words|words.contains(&subject)));
            let dot=nodes.next().unwrap_or_else(||panic!("{fixture} missing {subject}"));
            assert!(nodes.next().is_none(),"{fixture} repeats {subject}");
            assert_eq!(dot.attribute("data-rv-mark").and_then(|key|key.split(';')
                .find_map(|field|field.strip_prefix("g="))),Some(lane),"{fixture} {attr}");
            let words=dot.attribute(attr).unwrap();
            let end=words.find(&format!("immutable borrow of {input} ends")).unwrap_or_else(||panic!("{words}"));
            assert!(words.find(&subject).unwrap()<end,"{words}");
        }
    }
}

#[test]
fn guard_attempt_shadowed_name() {
    guard_restriction("shadow_match_arm",None,"opt@L9:dot:","13.0","bb6[1]","the Some part of opt","n");
}

#[test]
fn guard_attempt_borrow_in_test() {
    guard_restriction("match_guard_borrow",None,"opt@L6:dot:","18.0","bb7[1]","the Some part of opt","n");
}

#[test]
fn guard_attempt_let_chain_borrows() {
    // The first arm takes 0. bb9 chooses bb10 for every other
    // value. Only this second arm calls last and then check.
    let dir=tempfile::tempdir().unwrap();
    let (svg,side)=render_with_census(dir.path(),"match_guard_let_chain",true);
    let doc=Document::parse(&svg).unwrap();
    for id in ["s@b4_p1@L7:dot:","words@L7:dot:"] {
        let x=doc.descendants().find(|n|n.attribute("data-rv-id").is_some_and(|s|s.starts_with(id))).unwrap();
        let key=x.attribute("data-rv-mark").unwrap();
        assert!(key.split(';').any(|part|part=="g=44.1"),"{id} {key}");
    }
    let rows=side["records"].as_array().unwrap();
    assert!(rows.iter().any(|q|q["fact"]["loan"]["issue"]=="bb20[5]" &&
        q["witness"]=="Edge(bb20[7], bb21[0])" && q["mark"].as_str().unwrap().starts_with("s@b4_p1@L7:dot:")));
}

#[test]
fn guard_attempt_second_pattern_after_literal_test() {
    // bb18 selects bb19 (then bb22) only for a nonzero second
    // field. The literal pattern on arm zero never borrows for x.
    let dir=tempfile::tempdir().unwrap();
    let (svg,side)=render_with_census(dir.path(),"box_payload_whole_move_898",true);
    let doc=Document::parse(&svg).unwrap();
    let mut dots=doc.descendants().filter(|n|n.attribute("data-rv-id")
        .is_some_and(|s|s.starts_with("b2@L19:dot:")));
    // Each of the guard's two edges ends the loan on its own arm.
    let mut on=|leg:&str| {
        let dot=dots.next().unwrap();
        let key=dot.attribute("data-rv-mark").unwrap();
        assert!(key.split(';').any(|part|part==leg),"{key}");
        dot
    };
    let (first,second)=(on("g=127.1"),on("g=127.2"));
    assert!(dots.next().is_none());
    for attr in [replay::TEXT,replay::BRIEF] {
        let text=first.attribute(attr).unwrap();
        assert!(text.contains("for x") && !text.contains("both paths"),"{text}");
        assert!(second.attribute(attr).unwrap().contains("borrow of *b2 ends"));
    }
    let rows=side["records"].as_array().unwrap();
    for (dot,cut) in [(first,"Point(At(bb22[1]))"),(first,"Edge(bb28[4], bb28[5])"),(second,"Edge(bb22[8], bb29[0])")] {
        assert!(rows.iter().any(|q|q["witness"]==cut && q["fact"]["loan"]["issue"]=="bb22[1]" &&
            q["mark"]==dot.attribute("data-rv-id").unwrap()),"{cut}");
    }
}

#[test]
fn guard_attempt_variant_field() {
    guard_restriction("guard_field",Some(r#"
struct LeafTag(i32);
impl Drop for LeafTag {
    fn drop(&mut self) {}
}

enum BTree {
    Split { tag: LeafTag, left: Box<BTree>, right: Box<BTree> },
    Leaf(i32),
}

fn take_branch(tree: BTree, go_left: bool) -> Box<BTree> {
    match tree {
        BTree::Split { left, .. } if go_left => left,
        BTree::Split { right, .. } => right,
        BTree::Leaf(v) => Box::new(BTree::Leaf(v)),
    }
}
"#),
        "tree@L14:dot:","6.0","bb6[1]","left in the Split variant of tree","left");
}

#[test]
fn guard_attempt_closure() {
    guard_restriction("closure_in_guard",Some(r#"
fn check_match(opt: Option<String>) -> String {
    match opt {
        Some(s) if (|| s.starts_with('a'))() => s,
        Some(s) => s,
        None => String::new(),
    }
}
"#),
        "opt@L4:dot:","4.0","bb6[1]","the String in opt","s");
}

#[test]
fn guard_attempt_second_binding() {
    guard_restriction("guard_in_loop",Some(r#"
enum Chain {
    Link(String, Box<Chain>),
    End,
}

fn count_nonempty(mut cur: Chain) -> usize {
    let mut n = 0;
    loop {
        match cur {
            Chain::Link(s, rest) if s.is_empty() => {
                cur = *rest;
                continue;
            }
            Chain::Link(_s, rest) => {
                n += 1;
                cur = *rest;
            }
            Chain::End => break,
        }
    }
    n
}
"#),
        "cur@L11:dot:","10.0","bb8[3]","the second field of Link(…) in cur","rest");
}

#[test]
fn guard_attempt_precedes_its_releases() {
    guard_restriction("p4_arm_identity",None,"v@b5_p0@L8:dot:","","bb3[1]","the String in v","s");
}

#[test]
fn guard_attempt_two_calls_in_source_order() {
    // MIR bb6[9] calls push and resumes at bb7. Only then is the
    // borrow at bb7[5] issued for len. bb7[6] returns to bb8.
    let dir=tempfile::tempdir().unwrap();
    let (svg,rows)=render(dir.path(),"match_guard_lends_mut_248");
    for (role,issue,end) in [
        ("dot","bb6[6]","Edge(bb6[9], bb7[0])"),
        ("call","bb7[5]","Edge(bb7[6], bb8[0])"),
    ] {
        let id=format!("v@L5:{role}:");
        let release=rows.iter().find(|r|r["fact"]["kind"]=="End" &&
            r["fact"]["loan"]["issue"]==issue && r["witness"]==end).unwrap();
        assert!(release["mark"].as_str().unwrap().starts_with(&id),"{id} {release}");
        let doc=Document::parse(&svg).unwrap();
        let node=doc.descendants().find(|n|n.attribute("data-rv-id")
            .is_some_and(|mark|mark.starts_with(&id))).unwrap();
        for key in [replay::TEXT,replay::BRIEF] {
            let w=node.attribute(key).unwrap();
            let call=if role=="dot" {"push"} else {"len"};
            assert!(w.find(call).unwrap()<w.find(" ends ").unwrap(),"{id} {w}");
        }
    }
}

// Check the raw strings in SVG order at a shared pixel. Also require
// each sentence to have the stated MIR witness. The browser tests
// separately compare what a pointer actually gets in both styles.
fn receiver_sequence(
    name: &str,
    source: Option<&str>,
    stem: &str,
    expected: &[(&str, &str, &str)],
) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, proofs) = if let Some(src) = source {
        render_source(dir.path(), name, src, true)
    } else {
        render_with_census(dir.path(), name, true)
    };
    let doc = Document::parse(&svg).unwrap();
    let rows = proofs["records"].as_array().unwrap();
    let mut position = None;
    let mut centre = None;
    for &(role, kind, at) in expected {
        let key = format!("{stem}:{role}:");
        let mut found = rows.iter().filter(|r| {
            r["fact"]["kind"] == kind
                && r["witness"] == at
                && r["mark"].as_str().is_some_and(|v| v.starts_with(&key))
        });
        let r = found
            .next()
            .unwrap_or_else(|| panic!("missing {kind} at {at} on {key}"));
        assert!(found.next().is_none(), "{key} {kind} {at}");
        let id = r["mark"].as_str().unwrap();
        let node = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(id))
            .unwrap();
        let (x, y) = if role == "dot" {
            ("cx", "cy")
        } else {
            ("x", "y")
        };
        let physical = if role=="dot" && node.has_tag_name("g"){
            let children=node.children().filter(|n| n.is_element()).collect::<Vec<_>>();
            assert_eq!(children.len(),2);
            assert!(children[0].has_tag_name("circle"));
            assert!(children[1].has_tag_name("polygon") && children[1].attribute("style").unwrap().contains("--rv-drop-notch"));
            children[0]
        } else {node};
        let on = (
            node.attribute("data-hash").unwrap(),
            physical.attribute(x).unwrap(),
            physical.attribute(y).unwrap(),
        );
        assert_eq!(centre.get_or_insert(on), &on);
        let mut offsets = [0; 2];
        for (i, (attr, style)) in [(replay::TEXT, "explain"), (replay::BRIEF, "brief")]
            .iter()
            .enumerate()
        {
            let text = node.attribute(*attr).unwrap();
            // The XML attribute contains HTML-escaped hover text.
            let sentence = r[*style]
                .as_str()
                .unwrap()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            assert!(!sentence.is_empty());
            offsets[i] = text
                .find(sentence.as_str())
                .unwrap_or_else(|| panic!("{id} missing {sentence} in {text}"));
        }
        if let Some((prev, earlier)) = position {
            assert!(
                (prev == "dot" && role == "call")
                    || (prev == role && offsets.into_iter().zip(earlier).all(|(a, b)| a > b)),
                "{id} {kind} {at}"
            );
        }
        position = Some((role, offsets));
    }
}

// A temporary may be drawn with a path, without circle coordinates.
// Every occurrence here must be on the same physical point, in both
// SVG attributes, and the serialized proof ranges must be valid.
fn operand_sequence(name: &str, stem: &str, expected: &[(&str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), name);
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let mut mark = None;
    let mut previous: Option<[usize; 2]> = None;
    for &(kind, at) in expected {
        let mut found = rows.iter().filter(|r| {
            r["fact"]["kind"] == kind
                && r["witness"] == at
                && r["mark"]
                    .as_str()
                    .is_some_and(|m| m.starts_with(&format!("{stem}:dot:")))
        });
        let r = found
            .next()
            .unwrap_or_else(|| panic!("missing {stem} {kind} at {at}"));
        assert!(found.next().is_none());
        let id = r["mark"].as_str().unwrap();
        assert_eq!(*mark.get_or_insert(id), id);
        let mut nodes = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id") == Some(id));
        let node = nodes.next().unwrap();
        assert!(nodes.next().is_none());
        let pos = [(replay::TEXT, "explain"), (replay::BRIEF, "brief")].map(|(attr, field)| {
            let words = node.attribute(attr).unwrap().replace("&amp;", "&");
            let phrase = r[field].as_str().unwrap();
            assert!(!phrase.is_empty());
            words
                .find(phrase)
                .unwrap_or_else(|| panic!("{phrase} in {words}"))
        });
        if let Some(first) = previous {
            assert!(
                pos[0] > first[0] && pos[1] > first[1],
                "{stem}: {kind} {at} {first:?} -> {pos:?}"
            );
        }
        previous = Some(pos);
    }
}

#[test]
fn operand_visit_copy_before_extraction_and_return() {
    // In bb2 the compiler copies _2 into _8, then calls Try::branch
    // on _8. The value in bb6 and the residual in bb7 both follow it.
    operand_sequence(
        "arm_value_after_early_exit_1501",
        "o@L45",
        &[
            ("Copy", "Point(At(bb2[3]))"),
            ("Handoff", "Point(At(bb2[4]))"),
            ("Copy", "Point(At(bb6[2]))"),
            ("Result", "Edge(bb7[4], bb8[0])"),
        ],
    );
}

#[test]
fn operand_visit_local_try_block_in_loop() {
    // The success path in bb42 is local to the iteration and has no
    // residual-return caption on the operand.
    operand_sequence(
        "try_block_drops_1656",
        "next@L48",
        &[
            ("Copy", "Point(At(bb37[5]))"),
            ("Handoff", "Point(At(bb37[6]))"),
            ("Copy", "Point(At(bb42[2]))"),
        ],
    );
}

#[test]
fn operand_visit_move_before_either_outcome() {
    // The Result moves into the operator. Its Continue
    // payload moves out on the success edge only.
    operand_sequence(
        "try_reassign_1151",
        "r@L28",
        &[
            ("Consumed", "Point(At(bb2[3]))"),
            ("Handoff", "Point(At(bb2[4]))"),
            ("Consumed", "Point(At(bb6[2]))"),
            ("Result", "Edge(bb7[4], bb8[0])"),
        ],
    );
}

#[test]
fn operand_visit_box_contents() {
    operand_sequence(
        "known_bugs/1699_try_projected_place",
        "nested@L13",
        &[
            ("Move", "Point(At(bb2[5]))"),
            ("Handoff", "Point(At(bb2[6]))"),
            ("Result", "Edge(bb7[4], bb8[0])"),
        ],
    );
}

#[test]
fn operand_visit_early_exit_scope() {
    operand_sequence(
        "geometry_1907/rv3_1907_2711_27_arrow_along_leg",
        "o@L12",
        &[
            ("Consumed", "Point(At(bb2[5]))"),
            ("Handoff", "Point(At(bb2[6]))"),
            ("Result", "Edge(bb7[4], bb8[0])"),
            ("StorageEnd", "Point(At(bb27[0]))"),
        ],
    );
}

#[test]
fn operand_visit_loop_string() {
    // Each pass borrows _36. Deref returns _33, _32 reborrows it and
    // push_str accepts _32 before the temporary drop in bb18.
    operand_sequence(
        "let_else_borrow_ends_in_else_1573",
        "(temporary_2)@L52",
        &[
            ("Relay", "Edge(bb16[3], bb17[0])"),
            ("Drop", "Point(At(bb18[2]))"),
        ],
    );
}

#[test]
fn operand_visit_temporary_slice_adjustment() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "nfix1_neon_p40_argument_owner");
    let doc = Document::parse(&svg).unwrap();
    let entry = rows
        .iter()
        .find(|r| {
            r["body"] == 4
                && r["fact"]["kind"] == "Relay"
                && r["witness"] == "Edge(bb22[3], bb23[0])"
        })
        .unwrap();
    let id = entry["mark"].as_str().unwrap();
    let node = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        let text = node.attribute(attr).unwrap().replace("&amp;", "&");
        assert!(
            text.contains("Deref") && text.contains("&String to &str"),
            "{text}"
        );
        assert!(
            text.find("push_str").unwrap() < text.find("drop").unwrap(),
            "{text}"
        );
    }
}

#[test]
fn operand_visit_temporary_after_extraction() {
    // bb6 writes the String into _8. The reference returned by Deref
    // feeds push_str before drop(_8), all on the Continue edge.
    operand_sequence(
        "try_reassign_1151",
        "(temporary)@b12_p0@L58",
        &[
            ("Consumed", "Point(At(bb6[2]))"),
            ("Relay", "Edge(bb9[3], bb10[0])"),
            ("Drop", "Point(At(bb11[2]))"),
        ],
    );
}

#[test]
fn operand_visit_two_temporary_exits() {
    // The guard calls starts_with before *either* edge drops _11.
    operand_sequence(
        "match_guard_temporary_1167",
        "(temporary)@b5_p2@L26",
        &[
            ("Relay", "Edge(bb8[1], bb9[0])"),
            ("Drop", "Point(At(bb13[0]))"),
        ],
    );
}

#[test]
fn operand_visit_conditional_coercion() {
    // bb8[1] calls <String as Deref>::deref on &_11. The trait
    // name is still Deref inside the conditional Brief.
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "match_guard_temporary_1167");
    let doc = Document::parse(&svg).unwrap();
    let entry = rows
        .iter()
        .find(|r| {
            r["body"] == 5 && r["fact"]["kind"] == "Relay" && r["witness"] == "Edge(bb8[1], bb9[0])"
        })
        .unwrap();
    let id = entry["mark"].as_str().unwrap();
    let node = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap();
    let text = node.attribute(replay::BRIEF).unwrap().replace("&amp;", "&");
    assert!(
        text.contains("coercion from &String to &str via Deref. Immutable reborrow"),
        "{text}"
    );
}

#[test]
fn operand_visit_free_function() {
    operand_sequence("extended_temporary", "(temporary_4)@L20", &[
        ("Relay", "Edge(bb9[2], bb10[0])"),
        ("Drop", "Point(At(bb11[1]))"),
    ]);
}

#[test]
fn indirect_flow_success_move_precedes_indexing() {
    // bb10[2] moves _12 into _5 before the index_mut borrow at
    // bb13[3]. On the normal edge of drop((*_13)), bb15 installs
    // _5. The loan then ends on the edge to bb15[1].
    receiver_sequence("try_reassign_1151", None, "v@L43", &[
        ("dot", "Consumed", "Point(At(bb10[2]))"),
        ("dot", "CopyBehavior", "Point(At(bb10[2]))"),
        ("dot", "IndirectWrite", "Point(At(bb15[0]))"),
        ("dot", "End", "Edge(bb15[0], bb15[1])"),
    ]);
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "try_reassign_1151");
    let doc = Document::parse(&svg).unwrap();
    let write = rows.iter().find(|p| p["body"] == 10 && p["fact"]["kind"] == "IndirectWrite"
        && p["witness"] == "Point(At(bb15[0]))").unwrap();
    let call = doc.descendants().find(|n| n.attribute("data-rv-id")
        .is_some_and(|s| s.starts_with("v@L43:call:"))).unwrap();
    let target = call.attribute(replay::BEFORE).unwrap().split_whitespace().next().unwrap();
    assert_eq!(target.parse::<u64>().unwrap(), write["id"]);
}

#[test]
fn indirect_flow_previous_operand_can_end_first() {
    // _11 is read through the shared pointer before the mutable
    // borrow of _1 supplies _14 to the store in bb8.
    joined_interval("index_assign", "v@L14", &[
        "Point(At(bb6[6]))", "Edge(bb7[0], bb7[1])",
        "Point(At(bb7[4]))", "Point(At(bb8[1]))", "Edge(bb8[1], bb8[2])",
    ]);
}

#[test]
fn indirect_flow_write_before_boundary() {
    // _5 = &mut (*_1) is the final direct use of v, not the write
    // through _4. The proof of the boundary uses the later release edge.
    let rows = joined_interval("compound_assign", "v@b6_p0@L10", &[
        "Point(At(bb0[4]))", "Edge(bb2[0], bb2[1])",
        "Point(At(bb2[0]))", "Edge(bb2[0], bb2[1])",
    ]);
    let dots = rows.iter().filter(|p| p["mark"].as_str()
        .is_some_and(|s| s.starts_with("v@b6_p0@L10:dot:"))).collect::<Vec<_>>();
    assert_eq!(dots.len(), 3);
    assert_eq!(dots[0]["fact"]["kind"], "CallerBoundary");
    assert_eq!(dots[0]["fact"]["boundary"]["Reborrow"]["issue"], "bb0[4]");
    assert_eq!(dots[0]["last_read"], "bb0[4]");
    assert_eq!(dots[0]["explain"], "This reborrow is the last direct use of parameter v.");
    assert_eq!(dots[0]["brief"], "Last direct use of v for this reborrow.");
    assert_eq!(dots[1]["fact"]["kind"], "IndirectWrite");
    assert_eq!(dots[2]["fact"]["kind"], "End");
}

#[test]
fn indirect_flow_deref_then_guard_then_release() {
    // _11 points to the Rc. Deref returns in bb4, the write through
    // _6 in bb7 precedes the destructor of the RefMut in _8.
    joined_interval("c15_08_rc_refcell", "value@L7", &[
        "Point(At(bb3[9]))", "Edge(bb3[10], bb4[0])",
        "Point(At(bb7[0]))", "Edge(bb7[1], bb8[0])",
    ]);
}

#[test]
fn indirect_flow_write_on_another_row() {
    // The entry loan is issued in bb9. In bb13 the write to *_16
    // and the release are on the same source row.
    receiver_sequence("c8_14_hashmap_entry", None, "map@L8", &[
        ("dot", "IndirectWrite", "Point(At(bb13[0]))"),
        ("dot", "End", "Edge(bb13[0], bb13[1])"),
    ]);
}

#[test]
fn indirect_flow_write_before_different_field() {
    // The store to field 0 in bb6[0] precedes the borrow of field 1.
    receiver_sequence("ref_move_fields_2024", None, "n@L9", &[
        ("dot", "Store", "Point(At(bb5[1]))"),
        ("dot", "Move", "Point(At(bb5[1]))"),
        ("dot", "IndirectWrite", "Point(At(bb6[0]))"),
        ("dot", "LastUse", "Point(At(bb6[3]))"),
        ("dot", "Reserve", "Point(At(bb6[3]))"),
        ("dot", "Activate", "Edge(bb6[4], bb7[0])"),
        ("dot", "End", "Edge(bb6[4], bb7[0])"),
        ("dot", "StorageEnd", "Point(At(bb7[3]))"),
    ]);
}

#[test]
fn indirect_flow_success_is_not_the_other_argument() {
    // The early exits drop _3, _17 and _27 respectively. Each
    // success moves a different local into the final argument.
    for (line, from, read, call) in [
        (14, "Edge(bb1[7], bb2[0])", "Point(At(bb6[2]))", "Point(At(bb9[1]))"),
        (17, "Edge(bb14[9], bb15[0])", "Point(At(bb19[2]))", "Point(At(bb22[1]))"),
        (18, "Edge(bb24[8], bb25[0])", "Point(At(bb29[2]))", "Point(At(bb32[1]))"),
    ] {
        receiver_sequence("call_arg_before_try_1195", None, &format!("bar>@L{line}"), &[
            ("fn", "Relay", from), ("fn", "Consumed", read),
            ("fn", "Handoff", read), ("fn", "Handoff", call),
        ]);
    }
}

#[test]
fn indirect_flow_success_after_ok_is_distinct_from_r() {
    // r supplies _16 to ok. _21 is then extracted from Continue.
    receiver_sequence("edition2024/cn2w2_producers_batch_b", None, "r@b22_p1>ok@L52", &[
        ("fn", "Relay", "Edge(bb7[9], bb8[0])"),
        ("fn", "Consumed", "Point(At(bb12[2]))"),
        ("fn", "Handoff", "Point(At(bb12[2]))"),
        ("fn", "Handoff", "Point(At(bb15[1]))"),
    ]);
}

#[test]
fn relay_after_both_inputs_when_reborrowed() {
    // bb27 reborrows _61 and _63 as _60 and _62. Only the result
    // _59 returned from longest can supply _58 for holder in bb28.
    receiver_sequence(
        "edition2024/rv3_1969_00016",
        None,
        "s@b19_p3@L44",
        &[
            ("call", "Borrow", "Point(At(bb27[9]))"),
            ("call", "Borrow", "Point(At(bb27[13]))"),
            ("call", "Relay", "Edge(bb27[15], bb28[0])"),
        ],
    );
}

#[test]
fn relay_after_both_inputs_when_passed_directly() {
    // The same function uses _104 and _106 at bb49[17]. The return
    // value _103 is the argument of take_gen at bb50[2].
    receiver_sequence(
        "edition2024/rv3_1969_00016",
        None,
        "s@b19_p3@L58",
        &[
            ("call", "Borrow", "Point(At(bb49[11]))"),
            ("call", "Borrow", "Point(At(bb49[15]))"),
            ("call", "Relay", "Edge(bb49[17], bb50[0])"),
        ],
    );
}

#[test]
fn relay_after_the_guard_deref_input() {
    // In value, _14 supplies deref at bb6[14]. Its result _13 is
    // reborrowed as _12 at bb7[0] before str::to_uppercase.
    receiver_sequence(
        "match_guard_temporary_1167",
        None,
        "s@L26",
        &[
            ("dot", "Borrow", "Point(At(bb6[13]))"),
            ("dot", "Relay", "Edge(bb6[14], bb7[0])"),
            ("dot", "End", "Edge(bb7[2], bb8[0])"),
        ],
    );
}

#[test]
fn receiver_interval_push_len() {
    // bb3[7] borrows for len between the reservation and the push in bb4.
    receiver_sequence(
        "crfix2_twophase_push_len",
        None,
        "v@L12",
        &[
            ("dot", "Reserve", "Point(At(bb3[4]))"),
            ("dot", "Borrow", "Point(At(bb3[7]))"),
            ("dot", "End", "Edge(bb3[8], bb4[0])"),
            ("dot", "Relay", "Edge(bb3[8], bb4[0])"),
            ("call", "Activate", "Edge(bb4[1], bb5[0])"),
            ("call", "End", "Edge(bb4[1], bb5[0])"),
        ],
    );
}

#[test]
fn receiver_interval_indexed_value() {
    // Index::index returns to bb6. Clone::clone returns to bb7 before push.
    receiver_sequence(
        "crfix2_twophase_index",
        None,
        "v@L5",
        &[
            ("dot", "Reserve", "Point(At(bb5[4]))"),
            ("dot", "Borrow", "Point(At(bb5[9]))"),
            ("dot", "Relay", "Edge(bb5[10], bb6[0])"),
            ("dot", "End", "Edge(bb6[2], bb7[0])"),
            ("dot", "Relay", "Edge(bb6[2], bb7[0])"),
            ("call", "Activate", "Edge(bb7[1], bb8[0])"),
            ("call", "End", "Edge(bb7[1], bb8[0])"),
        ],
    );
}

#[test]
fn receiver_interval_shadowed_receiver() {
    // The None arm calls len on the second label before push_str.
    receiver_sequence(
        "nfix1_neon_p11_shadow_mut",
        None,
        "label₂@L13",
        &[
            ("dot", "Reserve", "Point(At(bb4[5]))"),
            ("dot", "Borrow", "Point(At(bb4[14]))"),
            ("dot", "End", "Edge(bb4[15], bb8[0])"),
            ("call", "Activate", "Edge(bb10[2], bb11[0])"),
            ("call", "End", "Edge(bb10[2], bb11[0])"),
        ],
    );
}

#[test]
fn receiver_interval_saved_field() {
    // The field is overwritten before the shared reborrow in bb30[23].
    receiver_sequence(
        "nrfix2_twophase_repoint",
        None,
        "h.r@L29",
        &[
            ("dot", "Reserve", "Point(At(bb30[13]))"),
            ("dot", "Store", "Point(At(bb30[19]))"),
            ("dot", "Handoff", "Point(At(bb30[19]))"),
            ("dot", "End", "Edge(bb30[19], bb30[20])"),
            ("dot", "Borrow", "Point(At(bb30[23]))"),
            ("dot", "End", "Edge(bb30[24], bb31[0])"),
            ("call", "Activate", "Point(At(bb31[1]))"),
        ],
    );
}

#[test]
fn receiver_interval_saved_limit() {
    // The old q is last used at reservation, the new one at the len reborrow.
    receiver_sequence(
        "nrfix2_twophase_repoint",
        None,
        "q@L19",
        &[
            ("dot", "Reserve", "Point(At(bb6[7]))"),
            ("dot", "DirectLimit", "Point(At(bb6[7]))"),
            ("dot", "Store", "Point(At(bb6[13]))"),
            ("dot", "Handoff", "Point(At(bb6[13]))"),
            ("dot", "End", "Edge(bb6[13], bb6[14])"),
            ("dot", "Borrow", "Point(At(bb6[17]))"),
            ("dot", "LastUse", "Point(At(bb6[17]))"),
            ("dot", "End", "Edge(bb6[18], bb7[0])"),
            ("dot", "Activate", "Point(At(bb7[1]))"),
        ],
    );
}

#[test]
fn receiver_interval_returned_reborrow() {
    // get_mut returns to bb6, then push_str uses the returned reference.
    receiver_sequence(
        "nfix1_neon_p03_callee_name",
        None,
        "e@b5_p0@L14",
        &[
            ("dot", "Reserve", "Point(At(bb5[6]))"),
            ("dot", "Activate", "Point(At(bb5[7]))"),
            ("call", "Relay", "Edge(bb5[7], bb6[0])"),
            ("call", "End", "Edge(bb6[6], bb7[0])"),
        ],
    );
}

#[test]
fn receiver_interval_prior_let() {
    // The first test has two releases. Only its success leg reaches bb6.
    receiver_sequence(
        "rv3_issues/1597_letchain_call_read_order",
        None,
        "o@L3",
        &[
            ("dot", "Borrow", "Point(At(bb2[3]))"),
            ("dot", "End", "Edge(bb2[6], bb10[0])"),
            ("dot", "End", "Edge(bb4[6], bb5[0])"),
            ("dot", "Reserve", "Point(At(bb6[4]))"),
            ("dot", "Activate", "Point(At(bb6[5]))"),
            ("call", "Relay", "Edge(bb6[5], bb7[0])"),
            ("call", "End", "Edge(bb8[1], bb8[2])"),
        ],
    );
}

#[test]
fn receiver_interval_closure_input() {
    // Rust packs the reborrow into a tuple for the FnMut invocation.
    receiver_sequence(
        "closure_call_mutref_var",
        None,
        "ru@L9",
        &[
            ("dot", "Reserve", "Point(At(bb1[12]))"),
            ("dot", "Handoff", "Point(At(bb1[12]))"),
            ("dot", "Activate", "Point(At(bb1[13]))"),
            ("dot", "End", "Edge(bb1[14], bb2[0])"),
        ],
    );
}

#[test]
fn receiver_interval_late_release() {
    // as_mut returns to bb12, then unwrap consumes its result.
    receiver_sequence(
        "dead_loan_note_row_1443",
        None,
        "o7@L17",
        &[
            ("dot", "Reserve", "Point(At(bb11[4]))"),
            ("dot", "Activate", "Point(At(bb11[5]))"),
            ("call", "Relay", "Edge(bb11[5], bb12[0])"),
            ("call", "End", "Edge(bb13[1], bb13[2])"),
        ],
    );
}

#[test]
fn receiver_interval_reference_field() {
    // The reborrow of *w.0 in bb17 precedes the push terminator.
    receiver_sequence(
        "tuple_struct_ref_field_1197",
        None,
        "w.0@L21",
        &[
            ("dot", "Reserve", "Point(At(bb17[15]))"),
            ("dot", "Activate", "Edge(bb17[16], bb18[0])"),
            ("dot", "End", "Edge(bb17[16], bb18[0])"),
        ],
    );
}

#[test]
fn receiver_interval_across_passes() {
    // The None leg at bb6 terminates a borrow already activated on this pass.
    receiver_sequence(
        "cursor_nested_option_box_2023",
        None,
        "n@L8",
        &[
            ("dot", "Reserve", "Point(At(bb5[5]))"),
            ("dot", "Activate", "Point(At(bb5[6]))"),
            ("dot", "End", "Edge(bb6[3], bb10[0])"),
        ],
    );
}

#[test]
fn receiver_interval_reassignment() {
    // The loan through p.r starts before the replacement kills it.
    receiver_sequence(
        "self_assign_mut_ref_1556",
        None,
        "p.r@L24",
        &[
            ("dot", "Borrow", "Point(At(bb1[11]))"),
            ("dot", "Store", "Point(At(bb1[12]))"),
            ("dot", "Handoff", "Point(At(bb1[12]))"),
            ("dot", "End", "Edge(bb1[12], bb1[13])"),
        ],
    );
}

#[test]
fn receiver_interval_formatting() {
    // The argument is borrowed before new_display and released after _print.
    receiver_sequence(
        "p4_note_review",
        None,
        "r@b28_p0.0@L88",
        &[
            ("dot", "Borrow", "Point(At(bb3[7]))"),
            ("dot", "End", "Edge(bb5[4], bb6[0])"),
        ],
    );
}

#[test]
fn receiver_interval_question() {
    // Try::branch consumes the result in bb1. Only bb5 uses the payload.
    receiver_sequence(
        "receiver_option",
        Some(
            r#"fn write(mut o: Option<String>) -> Option<String> {
    o.as_mut()?.push('!');
    o
}
"#,
        ),
        "o@L2",
        &[
            ("dot", "Reserve", "Point(At(bb0[6]))"),
            ("dot", "Activate", "Point(At(bb0[7]))"),
            ("dot", "Handoff", "Point(At(bb1[1]))"),
            ("dot", "Consumed", "Point(At(bb5[2]))"),
            ("dot", "Handoff", "Point(At(bb5[2]))"),
            ("dot", "End", "Edge(bb5[5], bb8[0])"),
            ("dot", "Result", "Edge(bb6[4], bb7[0])"),
        ],
    );
}

#[test]
fn receiver_interval_overlapping() {
    // The earlier loan via r2 lasts through r3.push. Only r3 is reserved here.
    receiver_sequence(
        "ref_move_copy_wording",
        None,
        "r3@L11",
        &[
            ("dot", "Reserve", "Point(At(bb2[4]))"),
            ("dot", "LastUse", "Point(At(bb2[4]))"),
            ("dot", "Activate", "Edge(bb2[5], bb3[0])"),
            ("dot", "End", "Edge(bb2[5], bb3[0])"),
        ],
    );
}

#[test]
fn receiver_interval_split_question() {
    // The same call appears at two distinct centres on this row.
    // The conditional release belongs after the activation at the
    // reservation, not on the ? failure at bb7[1]. The read dot
    // carries the actual handoff to ? in bb2.
    let src = r#"fn write(mut o: Option<String>, flag: bool) -> Option<String> {
    if flag {
        o.as_mut()?.push('!');
    }
    o
}
"#;
    receiver_sequence(
        "receiver_option_if",
        Some(src),
        "o@L3",
        &[
            ("dot", "Reserve", "Point(At(bb1[6]))"),
            ("call", "Caption", "Point(At(bb1[7]))"),
            ("call", "End", "Edge(bb6[5], bb9[0])"),
        ],
    );
    receiver_sequence(
        "receiver_option_if",
        Some(src),
        "o@L3",
        &[
            ("dot", "Activate", "Point(At(bb1[7]))"),
            ("dot", "Handoff", "Point(At(bb2[1]))"),
            ("dot", "Consumed", "Point(At(bb6[2]))"),
            ("dot", "Handoff", "Point(At(bb6[2]))"),
            ("dot", "Result", "Edge(bb7[4], bb8[0])"),
        ],
    );
}

fn receiver_cue(fixture: &str, stem: &str, at: &str, caption: [&str; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, proofs) = render_with_census(dir.path(), fixture, true);
    let doc = Document::parse(&svg).unwrap();
    let records = proofs["records"].as_array().unwrap();
    let mark = |role: &str, kind: &str| {
        let key = format!("{stem}:{role}:");
        let mut rows = records.iter().filter(|p| {
            p["fact"]["kind"] == kind
                && p["witness"] == at
                && p["mark"].as_str().is_some_and(|m| m.starts_with(&key))
        });
        let row = rows.next().unwrap();
        assert!(rows.next().is_none());
        let id = row["mark"].as_str().unwrap();
        let node = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap();
        (node, row)
    };
    let (dot, activation) = mark("dot", "Activate");
    let (call, copy) = mark("call", "Caption");
    assert_eq!(copy["fact"]["label"]["Related"]["original"], activation["id"]);
    for (a, b) in [("cx", "x"), ("cy", "y"), ("data-hash", "data-hash")] {
        assert_eq!(dot.attribute(a).unwrap(), call.attribute(b).unwrap());
    }
    for (i, (attr, mode)) in [(replay::TEXT, "explain"), (replay::BRIEF, "brief")].iter().enumerate() {
        let text = dot.attribute(*attr).unwrap();
        assert_eq!(call.attribute(*attr).unwrap(), caption[i]);
        assert_eq!(activation[*mode], caption[i]);
        assert_eq!(text.matches(caption[i]).count(), 1);
        let start = text.find("needs ").unwrap();
        let act = text.find(caption[i]).unwrap();
        let end = text.rfind(" ends").unwrap();
        assert!(start < act && act < end, "{text}");
    }
}

#[test]
fn receiver_interval_qualified_field() {
    // bb2[8] reserves p.a and bb2[9] calls clear only inside the left arm.
    receiver_cue(
        "rv3_part_loan_arms",
        "p@b8_p1.a@L14",
        "Edge(bb2[9], bb3[0])",
        ["When left is true, clear borrows p.a mutably.", "When left is true, mutable borrow of p.a for clear."],
    );
}

#[test]
fn receiver_interval_per_pass() {
    // bb10[4] saves the receiver before the cast at bb10[8].
    receiver_cue(
        "closure_field_capture_through_ref_1093",
        "self@b12_p2.other@L36",
        "Edge(bb10[10], bb12[0])",
        ["On each pass, push borrows self.other mutably.", "On each pass, mutable borrow of self.other for push."],
    );
}

#[test]
fn receiver_interval_twice_none() {
    // Both None tests precede bb8[2]. bb8[3] enters as_mut and the borrow
    // through _24 ends in bb13 after the binding check.
    receiver_cue(
        "edition2024/progen_1906_1127_45_sibling_holder",
        "o@L7",
        "Point(At(bb8[3]))",
        [
            "When both tests match None, at the as_mut call, the mutable borrow of o blocks direct access until it ends.",
            "When both tests match None, mutable borrow of o at the as_mut call. Direct access blocked.",
        ],
    );
}

// Evaluation of an input on a separate row. The receiver is reserved
// earlier and activated later. The normal edge out of len ends the
// shared borrow before the outer method is called.
#[test]
fn multiline_input_insert() {
    receiver_sequence(
        "crfix2_twophase_multirow",
        None,
        "v@L6",
        &[
            ("dot", "Borrow", "Point(At(bb3[7]))"),
            ("call", "End", "Edge(bb3[8], bb4[0])"),
            ("call", "Relay", "Edge(bb3[8], bb4[0])"),
        ],
    );
}

#[test]
fn multiline_input_push_deref() {
    receiver_sequence(
        "known_bugs/1717_two_phase_multiline",
        None,
        "r@L12",
        &[
            ("dot", "Borrow", "Point(At(bb1[9]))"),
            ("dot", "LastUse", "Point(At(bb1[9]))"),
            ("call", "End", "Edge(bb1[10], bb2[0])"),
            ("call", "Relay", "Edge(bb1[10], bb2[0])"),
        ],
    );
}

#[test]
fn multiline_input_remove() {
    receiver_sequence(
        "known_bugs/1717_two_phase_multiline",
        None,
        "v@L15",
        &[
            ("dot", "Borrow", "Point(At(bb3[9]))"),
            ("call", "End", "Edge(bb3[10], bb4[0])"),
        ],
    );
}

#[test]
fn multiline_input_prior_borrow() {
    receiver_sequence(
        "reference_two_phase_reservation_1861",
        None,
        "r@b3_p0@L5",
        &[
            ("dot", "Borrow", "Point(At(bb3[10]))"),
            ("call", "End", "Edge(bb3[11], bb4[0])"),
            ("call", "Relay", "Edge(bb3[11], bb4[0])"),
        ],
    );
}

#[test]
fn multiline_input_result() {
    receiver_sequence(
        "rv3_facts_review_1833",
        None,
        "v@b12_p0@L43",
        &[
            ("dot", "Borrow", "Point(At(bb3[7]))"),
            ("call", "End", "Edge(bb3[8], bb4[0])"),
            ("call", "Relay", "Edge(bb3[8], bb4[0])"),
        ],
    );
}

#[test]
fn multiline_input_hold_end() {
    receiver_sequence(
        "rv3_issues/1621_two_phase_push_len_b",
        None,
        "r@L5",
        &[
            ("dot", "Borrow", "Point(At(bb1[9]))"),
            ("dot", "LastUse", "Point(At(bb1[9]))"),
            ("call", "End", "Edge(bb1[10], bb2[0])"),
            ("call", "Relay", "Edge(bb1[10], bb2[0])"),
        ],
    );
}

#[test]
fn multiline_input_arithmetic() {
    receiver_sequence(
        "rv3_issues/1717_two_phase_multiline_remove",
        None,
        "v@L4",
        &[
            ("dot", "Borrow", "Point(At(bb3[8]))"),
            ("call", "End", "Edge(bb3[9], bb4[0])"),
        ],
    );
}

#[test]
fn box_layout_drop_token() {
    // Token has Drop but size 0. bb1 of run splits before the move
    // out of *_2. After the join only one incoming path lacks Token.
    check("box_zst_drop_1608", &[
        ("b@L9-10:branch_line:", "The contents of b were moved out. You can’t read b, but you still own the Box.",
         "Contents were moved out of b. No whole use. You still own the Box."),
        ("b@L10-11:line:", "The contents of b may have been moved out. You can’t read b, but you still own the Box.",
         "Contents may have been moved out of b. No whole use. You still own the Box."),
        ("old@L15-16:line:", "The contents of old were moved out. You can’t read old, but you still own the Box.",
         "Contents were moved out of old. No whole use. You still own the Box."),
        ("pending@L25-26:line:", "The contents of pending may have been moved out. You can’t read pending, but you still own the Box.",
         "Contents may have been moved out of pending. No whole use. You still own the Box."),
    ], &["still owns its allocation", "Allocation still owned", "Box allocation for "]);
}

#[test]
fn box_layout_empty_destructor() {
    // The move into t leaves <Box<Token> as Drop>::drop but no drop
    // of *b. The separate drop(t) runs the Token destructor.
    check("rv3_owner_lines_1852", &[
        ("b@b16_p2@L58-61:line:", "You can’t read b, but you still own the Box.",
         "No whole use. You still own the Box."),
        ("b@b16_p2@L61:dot:", "Rust runs the Box destructor for b here. The contents of b aren’t dropped.",
         "Box destructor for b runs. No drop of b’s contents."),
    ], &[]);
}

#[test]
fn box_layout_partial() {
    paired_wording(r#"struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}
fn parts(flag: bool) {
    let b = Box::new((Token, ()));
    match *b {
        (t, _) if flag => drop(t),
        pair => drop(pair),
    }
}
"#, &[
        ("b@L8-9:branch_line:", "b.0 was moved out. You can’t read b, but you still own the Box. You can still read b.1.",
         "b.0 moved out. No whole use. You still own the Box. b.1 still usable."),
        ("b@L11:dot:", "Rust runs the Box destructor for b here. The contents of b aren’t dropped.",
         "Box destructor for b runs. No drop of b’s contents."),
    ]);
}

#[test]
fn box_layout_generic() {
    paired_wording(r#"fn choose<T>(b: Box<T>, take: bool) {
    if take {
        drop(*b);
    }
}
fn unpack<T>(item: Box<T>) {
    let t = *item;
    drop(t);
}
"#, &[
        ("b@L4-5:line:", "The contents of b may have been moved out. You can’t read b, but you still own the Box.",
         "Contents may have been moved out of b. No whole use. You still own the Box."),
        ("item@L9:dot:", "Rust runs the Box destructor for item here. The contents of item aren’t dropped.",
         "Box destructor for item runs. No drop of item’s contents."),
    ]);
}

#[test]
fn box_layout_same_name() {
    paired_wording(r#"struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}
fn main() {
    let b = Box::new(Token);
    let t = *b;
    let b = Box::new(String::new());
    let s = *b;
    drop(t);
    drop(s);
}
"#, &[
        ("b@L12:dot:", "Rust runs the Box destructor for b here. The contents of b aren’t dropped.",
         "Box destructor for b runs. No drop of b’s contents."),
        ("b₂@L12:dot:", "Rust frees the Box allocation for b₂ without dropping its contents.",
         "Only the Box allocation for b₂ is freed."),
    ]);
}

// The same hover keeps separate serialized proofs on both shapes.
// The actual browser tests exercise the join in all three viewers.
// Here the order of the proof witnesses is fixed by rustc's NLL MIR.
fn joined_interval(name: &str, label: &str, points: &[&str]) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), name);
    let doc = Document::parse(&svg).unwrap();
    assert_eq!(replay::audit(&doc, &svg, &rows, &rows), Ok(()));
    let select = |role: &str| {
        let key = format!("{label}:{role}:");
        rows.iter().filter(|p| p["panel"] == "timeline" && p["mark"].as_str()
            .is_some_and(|s| s.starts_with(&key))).collect::<Vec<_>>()
    };
    let calls = select("call");
    let dots = select("dot");
    let call = doc.descendants().find(|n| n.attribute("data-rv-id") == calls[0]["mark"].as_str()).unwrap();
    let plan = call.attribute(replay::BEFORE).expect("call must precede its own release");
    let mut targets = plan.split_whitespace().filter_map(|v| v.parse::<u64>().ok()).enumerate().peekable();
    let mut actual = Vec::new();
    for dot in dots {
        while targets.peek().is_some_and(|&(_, id)| dot["id"] == id) {
            let (i, _) = targets.next().unwrap();
            actual.push(calls[i]["witness"].as_str().unwrap());
        }
        actual.push(dot["witness"].as_str().unwrap());
    }
    assert!(targets.next().is_none());
    assert_eq!(actual.len(), calls.len() + select("dot").len());
    assert_eq!(actual, points);
    let altered = svg.replacen(&format!(r#"{}="{plan}""#, replay::BEFORE),
        &format!(r#"{}="999999""#, replay::BEFORE), 1);
    assert_eq!(replay::audit(&doc, &altered, &rows, &rows), Err("wrong position in shared tooltip"));
    rows
}

#[test]
fn joined_call_formatting_use() {
    // bw3 is issued by _12 = &(*_2). Its region ends on the _print return.
    joined_interval("advanced_deref2", "y@L8", &[
        "Point(At(bb2[6]))", "Point(At(bb2[6]))", "Edge(bb4[4], bb5[0])"]);
}

#[test]
fn joined_call_follows_the_store() {
    // The Some payload reaches x before x is borrowed for formatting.
    joined_interval("arm_one_line_borrow_return_710", "x@L4", &[
        "Point(At(bb9[1]))", "Point(At(bb9[6]))", "Point(At(bb9[6]))",
        "Edge(bb11[4], bb12[0])", "Point(At(bb12[5]))"]);
}

#[test]
fn joined_call_sequential_reads() {
    // arr[0].len() returns before arr[1] is borrowed for the second call.
    joined_interval("crfix2_repeat_array_slot", "arr@L8", &[
        "Point(At(bb4[0]))", "Edge(bb4[1], bb5[0])",
        "Point(At(bb6[0]))", "Edge(bb6[1], bb7[0])"]);
}

#[test]
fn joined_call_nested_reads() {
    // set's receiver _3 is prepared at [2]. get reads _6 and returns first.
    joined_interval("cell_through_ref_1149", "k@L10", &[
        "Point(At(bb0[2]))", "Point(At(bb0[6]))", "Point(At(bb0[6]))",
        "Edge(bb0[7], bb1[0])", "Edge(bb2[2], bb3[0])", "Edge(bb2[2], bb3[0])"]);
}

#[test]
fn joined_call_parameter_first() {
    joined_interval("arrow_tracks_1300", "s@b13_p4@L56", &[
        "Point(Before(bb0[0]))", "Point(At(bb0[2]))",
        "Edge(bb0[3], bb1[0])", "Edge(bb0[3], bb1[0])"]);
}

#[test]
fn joined_call_other_arm_stays_first() {
    joined_interval("assign_branch_keeps_ref_1430", "b@L17", &[
        "Edge(bb20[2], bb21[0])", "Point(At(bb22[4]))", "Edge(bb22[5], bb23[0])",
        "Edge(bb23[2], bb24[0])", "Point(At(bb24[2]))"]);
}

#[test]
fn joined_call_relay_then_borrow() {
    joined_interval("call_in_iter_loop", "t@L23", &[
        "Point(At(bb78[8]))", "Edge(bb78[9], bb79[0])", "Point(At(bb80[3]))",
        "Edge(bb80[4], bb81[0])", "Edge(bb80[4], bb81[0])"]);
}

#[test]
fn joined_call_projected_receiver() {
    joined_interval("vfix5_chain_operand_conditions", "self@b16_p1.0@L17", &[
        "Point(At(bb0[2]))", "Edge(bb0[3], bb1[0])"]);
}

#[test]
fn joined_call_after_loop_exit() {
    // _12 = &_2 and the normal output of _print share the loop exit.
    joined_interval("book/m_04_loop_break_string", "s@L9", &[
        "Point(At(bb6[7]))", "Edge(bb9[4], bb10[0])"]);
}

#[test]
fn joined_call_through_box_field() {
    // box_new borrows field 0 of *_2 into _9 at bb3[7].
    joined_interval("struct_literal_moves_1143", "b3@L30", &[
        "Point(At(bb3[7]))", "Edge(bb5[4], bb6[0])"]);
}

#[test]
fn joined_call_index_source_and_projection() {
    // copied borrows _1 into _8 before indexing and reborrowing **_7.
    joined_interval("borrow_elem_vec_of_refs_894", "tags@L26", &[
        "Point(At(bb3[6]))", "Edge(bb4[0], bb4[1])"]);
}

#[test]
fn joined_call_assertion_outcomes() {
    // _7 = &_1. The comparison writes _14, tested at bb3. Its other
    // branch enters assert_failed, whose unwind is the second cut.
    joined_interval("rv3_closure_return_join", "owned@b8_p2@L39", &[
        "Point(At(bb1[7]))", "Point(At(bb2[19]))",
        "Union([Edge(bb3[0], bb4[0]), Edge(bb5[18], bb19[0])])"]);
}

#[test]
fn joined_call_on_assertion_success() {
    // overwrite reborrows *_13 at bb5[8]. Only the success edge of
    // switchInt(_28) is the normal exit from this assertion.
    joined_interval("p4_indexed_review", "chosen@L11", &[
        "Point(At(bb5[8]))", "Point(At(bb9[15]))", "Point(At(bb5[8]))",
        "Edge(bb10[0], bb11[0])"]);
}

#[test]
fn iterator_origin_on_a_later_header() {
    // bb71 splits at next() for the loop over &q on L17. The move
    // into the iterator on L21 is earlier than that iterator's next.
    check("for_iterator_drop", &[
        ("it@L21:dot:", "When the loop on L17 runs out of items, it’s value has moved into the for loop.",
         "When the loop on L17 runs out of items, it moved into the for loop."),
        ("n@L13:dot:", "When the loop on L9 runs out of items, n’s resource has moved.",
         "When the loop on L9 runs out of items, n moved."),
    ], &[
        "When the loop runs out of items, it’s value has moved.",
        "When the loop runs out of items, it’s value has moved into the for loop.",
        "When the loop runs out of items, it moved into the for loop.",
        "When the loop on L21 runs out of items, it’s value has moved into the for loop.",
        "When the loop on L21 runs out of items, it moved into the for loop.",
    ]);
}

#[test]
fn existing_trait_object_moves() {
    // _15 keeps the old _11. _18 takes _8. _11 = move _18 as Box<dyn
    // FnOnce(i32)> retains this type after region erasure.
    check("rv3_issues/1704_fnonce_field_and_arg_reassign", &[
        ("f@L7:dot:", "For f, the value moved from g is already a boxed trait object. Rust checks its lifetime.",
         "For f, the value moved from g is already a boxed trait object."),
        ("g@L5:dot:", "This converts the result of Box::new to a boxed trait object for g.",
         "Convert the result of Box::new to a boxed trait object for g."),
    ], &["converts the value moved from g to a boxed trait object"]);
}

#[test]
fn existing_trait_object_reborrow() {
    // s: String is concrete. Both r and r2 refer to dyn Display.
    check("ref_cast_borrow_1175", &[
        ("r2@L19:dot:", "For r2, an immutable reference to *r is already an immutable trait object reference.",
         "For r2, an immutable reference to *r is already an immutable trait object reference."),
        ("r@L17:dot:", "This converts an immutable reference to s to an immutable trait object reference for r.",
         "Convert an immutable reference to s to an immutable trait object reference for r."),
    ], &["converts an immutable reference to *r"]);
}

#[test]
fn existing_trait_object_return() {
    // Box<dyn Shape>::as_ref provides &dyn Shape before the final cast.
    check("shapes/v13b_f01_dyn_box_largest", &[
        ("best@L24:dot:", "For the return value, an immutable reference to the target of as_ref’s result is already an immutable trait object reference.",
         "For the return value, an immutable reference to the target of as_ref’s result is already an immutable trait object reference."),
    ], &["converts an immutable reference to the target of as_ref’s result"]);
}
// Point and edge witnesses on the same final dot, in displayed order.
fn binding_visit(rows: &[Value], prefix: &str, expected: &[(&str, &str)]) {
    let actual = rows
        .iter()
        .filter(|q| q["panel"] == "timeline" && q["mark"].as_str().unwrap().starts_with(prefix))
        .map(|q| {
            (
                q["fact"]["kind"].as_str().unwrap(),
                q["witness"].as_str().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "{prefix}");
}

#[test]
fn receipt_visit_temporary_tuple_sources() {
    // temporary: _6 moves a, _7 moves b. _4 = (move _5, move _6, move _7).
    // bb5 assigns _8 from field 1, _9 from field 2. bb4 reverses that pair.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "or_pattern_join_review");
    let doc = Document::parse(&svg).unwrap();
    for (source, dest, step) in [
        ("a", "x", "first"),
        ("a", "y", "second"),
        ("b", "y", "first"),
        ("b", "x", "second"),
    ] {
        let prefix = format!("{source}@b5_p0@L15:dot:");
        let start = format!("With the {step} pattern, ");
        let from = doc
            .descendants()
            .find(|e| {
                e.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(&prefix))
            })
            .unwrap();
        let to = doc
            .descendants()
            .find(|e| {
                e.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(&format!("{dest}@b5_p2@L16:dot:")))
            })
            .unwrap();
        for (attr, predicate) in [
            (
                replay::TEXT,
                format!("{dest} receives the value moved from {source}."),
            ),
            (
                replay::BRIEF,
                format!("store the value moved from {source} in {dest}."),
            ),
        ] {
            let given = from.attribute(attr).unwrap();
            let taken = to.attribute(attr).unwrap();
            let gets =
                format!("{start}{dest} gets the value moved from {source} into the temporary.");
            assert_eq!(given.matches(&gets).count(), 1, "{given}");
            assert_eq!(given.matches("into the temporary.").count(), 2, "{given}");
            let position = taken.find(&format!("{start}{predicate}")).expect(taken);
            assert!(position < taken.find("ends").expect(taken), "{taken}");
        }
    }
}

#[test]
fn receipt_visit_whole_value_and_one_field() {
    // temporary_parent: _8.1 contains a, _8.2 contains b. bb13 moves
    // a.0 and b into x and y. bb12 moves a and b.0 into y and x.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "or_pattern_join_review");
    let doc = Document::parse(&svg).unwrap();
    for (step, field, whole) in [("first", "a", "b"), ("second", "b", "a")] {
        for attr in [replay::TEXT, replay::BRIEF] {
            let words = |key: &str| {
                doc.descendants()
                    .find(|e| {
                        e.attribute("data-rv-id")
                            .is_some_and(|id| id.starts_with(key))
                    })
                    .unwrap()
                    .attribute(attr)
                    .unwrap()
            };
            let head = format!("With the {step} pattern, ");
            let x = words("x@b7_p4@L38:dot:");
            let y = words("y@b7_p4@L38:dot:");
            let origin = words(&format!("{whole}@b7_p1@L37:dot:"));
            assert!(
                origin.contains(&format!(
                    "{head}y gets the value moved from {whole} into the temporary."
                )),
                "{origin}"
            );
            let (part, full) = if attr == replay::TEXT {
                (
                    format!("x receives the value from {field}.0."),
                    format!("y receives the value moved from {whole}."),
                )
            } else {
                (
                    format!("store the value from {field}.0 in x."),
                    format!("store the value moved from {whole} in y."),
                )
            };
            assert!(x.contains(&format!("{head}{part}")), "{x}");
            assert!(y.contains(&format!("{head}{full}")), "{y}");
        }
    }
}

fn push_after_receipt(svg: &str, rows: &[Value], key: &str, bb: usize, local: u32, line: u32) {
    let mut point = vec![];
    for (kind, slot) in [
        ("Store", 1),
        ("Handoff", 1),
        ("DirectLimit", 3),
        ("Reserve", 3),
        ("Activate", 4),
        ("End", 4),
        ("StorageEnd", 1),
        ("Caption", 1),
    ] {
        let witness = if slot == 4 {
            format!("Edge(bb{bb}[4], bb{}[0])", bb + 1)
        } else {
            let b = bb + usize::from(kind == "StorageEnd");
            format!("Point(At(bb{b}[{slot}]))")
        };
        point.push((kind, witness));
    }
    let expected = point
        .iter()
        .map(|(k, p)| (*k, p.as_str()))
        .collect::<Vec<_>>();
    binding_visit(rows, key, &expected);
    check_binding_site(rows, key, local, line);
    let doc = Document::parse(svg).unwrap();
    let dot = doc
        .descendants()
        .find(|e| {
            e.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with(key))
        })
        .unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        let text = dot.attribute(attr).unwrap();
        let moved = text.find("value moved from the Some part").expect(text);
        assert!(moved < text.find("push").expect(text), "{text}");
        assert!(moved < text.find("last direct use").expect(text), "{text}");
    }
}

// A shared display column adds the declaration of this exact local after the action.
fn check_binding_site(rows: &[Value], key: &str, local: u32, line: u32) {
    let notes: Vec<_> = rows
        .iter()
        .filter(|q| {
            q["mark"].as_str().unwrap().starts_with(key)
                && q["fact"]["label"]["Declaration"].is_object()
        })
        .collect();
    assert_eq!(notes.len(), 1, "{key}");
    let site = &notes[0]["fact"]["label"]["Declaration"];
    assert_eq!(site["place"]["id"]["local"], local, "{key}");
    assert_eq!(site["site"]["line"], line, "{key}");
}

#[test]
fn receipt_visit_some_before_push() {
    // bb35[1] _66 = move ((_59 as Some).0: &mut String),
    // bb35[3] _67 = &mut (*_66), bb35[4] push(move _67, '.').
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "cond_holder_local_ref_1475");
    push_after_receipt(&svg, &rows, "x@b3_p0@L45:dot:", 35, 66, 45);
}

#[test]
fn receipt_visit_two_bindings_called_e() {
    // In match_and_else the references occupy _11 and _19. Each
    // payload is moved at [1], reborrowed at [3] and used at [4].
    let dir = tempfile::tempdir().unwrap();
    let (svg, rows) = render(dir.path(), "same_name_bindings_1400");
    push_after_receipt(&svg, &rows, "e@b4_p1@L24:dot:", 11, 11, 24);
    push_after_receipt(&svg, &rows, "e@b4_p1@L29:dot:", 19, 19, 29);
}

#[test]
fn receipt_visit_conditional_last_use_of_old_reference() {
    // true calls write via _4 in bb3. Both paths assign _4 = move _8
    // at bb4[6]. Only then can _11 reborrow from the new _4.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "fork_release_marks_1884");
    binding_visit(
        &rows,
        "r@b6_p1@L19:dot:",
        &[
            ("DirectLimit", "Point(At(bb3[2]))"),
            ("Reserve", "Point(At(bb3[2]))"),
            ("Activate", "Edge(bb3[3], bb4[0])"),
            ("End", "Edge(bb3[3], bb4[0])"),
            ("Store", "Point(At(bb4[6]))"),
            ("Handoff", "Point(At(bb4[6]))"),
            ("LastUse", "Point(At(bb4[11]))"),
            ("Reserve", "Point(At(bb4[11]))"),
            ("Activate", "Edge(bb4[12], bb5[0])"),
            ("End", "Edge(bb4[12], bb5[0])"),
        ],
    );
}

#[test]
fn receipt_visit_both_versions_of_the_same_slot() {
    // b5 gets the reborrow _8 = &(*_4), then _4 gets _9 from
    // b5. The reborrow _11 = &(*_4) is the one reaching len.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "join_dot_fallback_1612");
    let mark = "a5@L41:dot:";
    binding_visit(
        &rows,
        mark,
        &[
            ("DirectLimit", "Point(At(bb3[1]))"),
            ("Store", "Point(At(bb3[6]))"),
            ("LastUse", "Point(At(bb3[10]))"),
            ("End", "Edge(bb3[11], bb4[0])"),
        ],
    );
    let old = rows
        .iter()
        .find(|q| q["mark"].as_str().unwrap().starts_with(mark))
        .unwrap();
    for style in ["explain", "brief"] {
        assert!(old[style]
            .as_str()
            .unwrap()
            .contains("last direct use of the current reference in a5 before reassignment."));
    }
}

#[test]
fn receipt_visit_swapped_operands_before_both_receipts() {
    // _10 = move _3 is the second tuple input. Field 0 supplies
    // _6 and _11 = &mut (*_6) before _3 = move _11 restores m1.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "borrow_end_nll");
    binding_visit(
        &rows,
        "m1@L70:dot:",
        &[
            ("Consumed", "Point(At(bb2[12]))"),
            ("DirectLimit", "Point(At(bb2[12]))"),
            ("Handoff", "Point(At(bb2[12]))"),
            ("Store", "Point(At(bb2[24]))"),
            ("Handoff", "Point(At(bb2[24]))"),
        ],
    );
}

#[test]
fn receipt_visit_one_formatting_borrow_on_both_triggers() {
    // _26 = &_20, the only borrow of s for this _print, in the
    // Some successor of the first iterator. Both triggers cite it.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "for_tuple_pattern_borrow");
    binding_visit(
        &rows,
        "s@b3_p0@L4:dot:",
        &[
            ("LastUse", "Point(At(bb16[11]))"),
            ("Borrow", "Point(At(bb16[11]))"),
            ("End", "Edge(bb20[4], bb21[0])"),
            ("Caption", "Point(At(bb16[11]))"),
        ],
    );
    check_binding_site(&rows, "s@b3_p0@L4:dot:", 20, 3);
    check_binding_site(&rows, "s@b3_p0@L4:call:", 20, 3);
    let find = |kind: &str| {
        rows.iter()
            .find(|q| {
                q["mark"].as_str().unwrap().starts_with("s@b3_p0@L4:")
                    && q["fact"]["kind"] == kind
                    && (kind != "Caption" || q["fact"]["label"]["Related"].is_object())
            })
            .unwrap()
    };
    let dot = find("Borrow");
    let call = find("Caption");
    assert_eq!(call["fact"]["label"]["Related"]["original"], dot["id"]);
    assert_eq!(call["witness"], dot["witness"]);
    for style in ["explain", "brief"] {
        assert_eq!(dot[style], call[style]);
        assert!(dot[style]
            .as_str()
            .unwrap()
            .starts_with("On each pass, println! borrows s immutably"));
    }
}

#[test]
fn receipt_visit_references_before_common_guard() {
    // Both stores to _9 precede _12 = &(*_9) at bb12[3].
    // There is no use left on the failure edge of bb13's switch.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(
        dir.path(),
        "edition2024/or_pattern_if_let_chain_ref_different_places",
    );
    binding_visit(
        &rows,
        "x@L3:dot:",
        &[
            ("Store", "Point(At(bb11[1]))"),
            ("Store", "Point(At(bb10[1]))"),
            ("End", "Edge(bb12[4], bb13[0])"),
            ("DirectLimit", "Edge(bb13[2], bb18[0])"),
        ],
    );
}

#[test]
fn receipt_visit_old_limits_on_opposite_incoming_legs() {
    // Both bb21 and bb24 replace _4. Only bb25 copies it. Each
    // incoming leg precedes the common store _4 = move _40 in bb27.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "assign_branch_keeps_ref_1430");
    binding_visit(
        &rows,
        "best@L17:dot:",
        &[
            ("Copy", "Point(At(bb25[1]))"),
            ("Handoff", "Point(At(bb25[1]))"),
            ("DirectLimit", "Edge(bb20[2], bb21[0])"),
            ("DirectLimit", "Edge(bb23[2], bb24[0])"),
            ("DirectLimit", "Point(At(bb25[1]))"),
            ("Store", "Point(At(bb27[1]))"),
            ("Handoff", "Point(At(bb27[1]))"),
            ("Handoff", "Point(At(bb27[1]))"),
            ("Handoff", "Point(At(bb27[1]))"),
        ],
    );
    // bb35 takes _62 and bb36 reborrows through _63. Only bb37
    // changes _63, then reborrows from the new reference for push.
    binding_visit(
        &rows,
        "m@L23:dot:",
        &[
            ("Borrow", "Point(At(bb36[1]))"),
            ("DirectLimit", "Edge(bb34[2], bb35[0])"),
            ("DirectLimit", "Point(At(bb36[1]))"),
            ("Store", "Point(At(bb37[2]))"),
            ("End", "Edge(bb37[2], bb37[3])"),
            ("Handoff", "Point(At(bb37[2]))"),
            ("Handoff", "Point(At(bb37[2]))"),
        ],
    );
}

#[test]
fn receipt_visit_one_branch_copies_the_old_slot() {
    // bb4 tests the return value of the call at bb3[8]. True
    // copies _3 at bb5[0], false takes &_2 via bb6. The assignment
    // to _3 follows both, before the later read at bb7[8].
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_reference_lender_titles");
    binding_visit(
        &rows,
        "r@L16:dot:",
        &[
            ("Copy", "Point(At(bb5[0]))"),
            ("Handoff", "Point(At(bb5[0]))"),
            ("DirectLimit", "Edge(bb4[0], bb6[0])"),
            ("DirectLimit", "Point(At(bb5[0]))"),
            ("Store", "Point(At(bb7[1]))"),
            ("Handoff", "Point(At(bb7[1]))"),
            ("Handoff", "Point(At(bb7[1]))"),
        ],
    );
}

#[test]
fn receipt_visit_qualified_call_picks_which_reference() {
    // The normal return of std::hint::black_box::<bool>(const true)
    // supplies _17, the discr at bb4[0]. Zero reaches bb6 and &_2.
    // Nonzero reaches bb5 and the copy of _3. Preserve the argument.
    check(
        "rv3_reference_lender_titles",
        &[(
            "r@L16:dot:",
            "When std::hint::black_box(true) is true, r receives a copy of r. When std::hint::black_box(true) is false, r receives an immutable reference to b.",
            "When std::hint::black_box(true) is true, store a copy of r in r. When std::hint::black_box(true) is false, store an immutable reference to b in r.",
        )],
        &[
            "When std::hint::black_box(true) is true, r receives an immutable reference to b.",
            "When std::hint::black_box(true) is false, store a copy of r in r.",
        ],
    );
}

#[test]
fn loan_order_borrow_of_reference_for_display() {
    // bb8[6] takes &_2. bb10[4] calls _print and returns into bb11.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "book/c6_10_match_guard");
    binding_visit(
        &rows,
        "msg@L8:dot:",
        &[
            ("DirectLimit", "Point(At(bb8[6]))"),
            ("End", "Edge(bb10[4], bb11[0])"),
        ],
    );
}

#[test]
fn loan_order_receipt_after_guard() {
    // _4 = &_2 for the guard. Only success copies _2 to _3, then
    // bb5[9] takes &_3. _print returns before StorageDead(_3).
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "match_on_borrow_binding_1235");
    binding_visit(
        &rows,
        "s@b6_p2@L22:dot:",
        &[
            ("GuardView", "Point(At(bb3[1]))"),
            ("Store", "Point(At(bb5[4]))"),
            ("Handoff", "Point(At(bb5[4]))"),
            ("DirectLimit", "Point(At(bb5[9]))"),
            ("End", "Edge(bb8[4], bb9[0])"),
            ("StorageEnd", "Point(At(bb9[5]))"),
        ],
    );
}

#[test]
fn loan_order_either_input_to_read() {
    // Each path takes &(*_5) and passes it to read. _14 in bb5 and
    // _12 in bb3 have distinct returns. Keep each triple together.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "aggregate_hold_end_1941");
    binding_visit(
        &rows,
        "r@b24_p1@L186:dot:",
        &[
            ("DirectLimit", "Point(At(bb5[2]))"),
            ("Borrow", "Point(At(bb5[2]))"),
            ("End", "Edge(bb5[3], bb6[0])"),
            ("DirectLimit", "Point(At(bb3[2]))"),
            ("Borrow", "Point(At(bb3[2]))"),
            ("End", "Edge(bb3[3], bb4[0])"),
        ],
    );
}

#[test]
fn loan_order_after_nested_match() {
    // bb9 assigns the first field reference to _6, then bb10 takes
    // &_6. The return of _print precedes StorageDead(_6) in bb14.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "or_pattern_nested_ref");
    binding_visit(
        &rows,
        "a@L4:dot:",
        &[
            ("Store", "Point(At(bb9[1]))"),
            ("DirectLimit", "Point(At(bb10[4]))"),
            ("End", "Edge(bb13[4], bb14[0])"),
            ("StorageEnd", "Point(At(bb14[6]))"),
        ],
    );
}

#[test]
fn loan_order_slice_passed_to_take() {
    // is_empty returns to bb4. Only bb5 takes &(*_4) and calls
    // Deref::deref, whose result _9 is reborrowed at bb7[0]. The call
    // take(move _8) at bb7[2] must receive the slice before it returns.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "p4_note_review");
    binding_visit(
        &rows,
        "x@b7_p0@L13:dot:",
        &[
            ("Store", "Point(At(bb3[2]))"),
            ("Borrow", "Point(At(bb3[3]))"),
            ("End", "Edge(bb3[7], bb3[8])"),
            ("Borrow", "Point(At(bb3[7]))"),
            ("End", "Edge(bb3[8], bb4[0])"),
            ("DirectLimit", "Edge(bb4[0], bb6[0])"),
            ("DirectLimit", "Point(At(bb5[6]))"),
            ("Borrow", "Point(At(bb5[6]))"),
            ("Relay", "Edge(bb5[7], bb7[0])"),
            ("End", "Edge(bb7[2], bb8[0])"),
            ("StorageEnd", "Point(At(bb6[2]))"),
            ("StorageEnd", "Point(At(bb8[2]))"),
        ],
    );
}

#[test]
fn loan_order_receiver_before_join() {
    // On the push leg, _7 = &mut (*_3) at bb2[2] precedes the call
    // and its return. All three must precede the join at bb6.
    let dir = tempfile::tempdir().unwrap();
    let (_, rows) = render(dir.path(), "rv3_release_occurrences");
    let before_join = rows
        .into_iter()
        .filter(|r| r["panel"] == "timeline" && r["mark"].as_str().unwrap().starts_with("r@b5_p2@L22:dot:"))
        .take(5)
        .collect::<Vec<_>>();
    binding_visit(
        &before_join,
        "r@b5_p2@L22:dot:",
        &[
            ("DirectLimit", "Point(At(bb2[2]))"),
            ("Reserve", "Point(At(bb2[2]))"),
            ("Activate", "Edge(bb2[3], bb3[0])"),
            ("End", "Edge(bb2[3], bb3[0])"),
            ("Join", "Point(Before(bb6[0]))"),
        ],
    );
}

#[test]
fn array_range_whole_use_requires_every_move() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "scope_drop_review");
    // large_empty. The operand of the second move is a[1..65].
    check_field_gap(&svg, "a@b12_p2@L25-26:line:", "",
        "a[0] through a[64] were moved out. You can’t use a as a whole.",
        "a[0] through a[64] moved out. No whole use of a.");
}

#[test]
fn array_range_preserves_a_hole() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "hole", r#"fn hole(a: [String; 16]) {
    let [front, _, rest @ ..] = a;
    drop(front);
    drop(rest);
}
"#, false);
    check_field_gap(&svg, "a@L2-5:line:", "",
        "a[0] and a[2] through a[15] were moved out. You can’t use a as a whole.",
        "a[0] and a[2] through a[15] moved out. No whole use of a.");
    assert!(svg.contains("Rust drops a[1]."));
    assert!(!svg.contains("a[0] through a[15]"));
    assert!(!svg.contains("a[1] through a[15]"));
}

#[path = "tooltip_v2/return_paths.rs"]
mod return_paths;

#[path = "tooltip_v2/converted_argument.rs"]
mod converted_argument;

#[path = "tooltip_v2/tracking_cut.rs"]
mod tracking_cut;

#[path = "tooltip_v2/geometry_routes.rs"]
mod geometry_routes;

#[path = "tooltip_v2/active_paths.rs"]
mod active_paths;

#[path = "tooltip_v2/source_occurrences.rs"]
mod source_occurrences;

#[path = "tooltip_v2/opposed_choices.rs"]
mod opposed_choices;

#[path = "tooltip_v2/write_gaps.rs"]
mod write_gaps;

#[path = "tooltip_v2/inactive_paths.rs"]
mod inactive_paths;

#[path = "tooltip_v2/closing_gaps.rs"]
mod closing_gaps;

#[path = "tooltip_v2/scope_glyphs.rs"]
mod scope_glyphs;
#[path = "tooltip_v2/drop_glyphs.rs"]
mod drop_glyphs;
#[path = "tooltip_v2/edge_clauses.rs"]
mod edge_clauses;
#[path = "tooltip_v2/skipped_moves.rs"]
mod skipped_moves;
#[path = "tooltip_v2/field_loans.rs"]
mod field_loans;
#[path = "tooltip_v2/held_loans.rs"]
mod held_loans;
#[path = "tooltip_v2/arm_lanes.rs"]
mod arm_lanes;
#[path = "tooltip_v2/loop_lanes.rs"]
mod loop_lanes;
#[path = "tooltip_v2/grey_lanes.rs"]
mod grey_lanes;
#[path = "tooltip_v2/exit_spurs.rs"]
mod exit_spurs;
#[path = "tooltip_v2/leaving_arms.rs"]
mod leaving_arms;
#[path = "tooltip_v2/line_styles.rs"]
mod line_styles;
#[path = "tooltip_v2/scope_columns.rs"]
mod scope_columns;
#[path = "tooltip_v2/earlier_questions.rs"]
mod earlier_questions;
#[path = "tooltip_v2/kept_borrows.rs"]
mod kept_borrows;
#[path = "tooltip_v2/loops_in_turn.rs"]
mod loops_in_turn;
#[path = "tooltip_v2/empty_variants.rs"]
mod empty_variants;
