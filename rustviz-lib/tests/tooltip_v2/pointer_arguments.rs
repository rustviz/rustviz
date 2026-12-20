//! A reference, its conversion to a raw pointer and the call using
//! that pointer are different MIR operations. Check both visible texts.
use super::*;

fn contains_pair(svg: &str, mark: &str, full: &str, short: &str) {
    let doc = Document::parse(svg).unwrap();
    assert!(
        doc.descendants().any(|n| {
            let includes = |attr: &str, text: &str| {
                n.attribute(attr)
                    .is_some_and(|s| s.replace("&amp;", "&").contains(text))
            };
            n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with(mark))
                && includes(replay::TEXT, full)
                && includes(replay::BRIEF, short)
        }),
        "missing {mark} {full} / {short}"
    );
}

fn conversion(svg: &str, source: &str, ty: &str, ordinal: usize, callee: &str) {
    let destination = format!("{ty} for argument {ordinal} of {callee}.");
    contains_pair(
        svg,
        "",
        &format!("Rust converts {source} to {destination}"),
        &format!("{source} as {destination}"),
    );
}

#[test]
fn distinct_projected_references_after_a_call() {
    // b24 bb4[8] addresses *(_4.0), bb6[9] addresses *(_4.1).
    // These name the two slots, not the referents after mutation.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_call_holders");
    // The arrow through slots.second also ends bw1, before the
    // distinct bw6 borrow in the second position. Keep both subjects.
    contains_pair(&svg,"b@b24_p1@L45:dot:",
        "Rust still tracks slots.second’s original &b. slots.second’s last direct use forms std::ptr::eq’s first *const String to compare addresses. The immutable borrow of b ends here. Rust borrows b immutably until it forms the second raw pointer",
        "Original &b for slots.second still tracked. Last direct use of slots.second as std::ptr::eq’s first *const String for comparing addresses. The immutable borrow of b ends. b borrowed immutably until the second raw pointer");
    conversion(&svg, "slots.first", "*const String", 1, "std::ptr::eq");
    assert!(!svg.contains("This is slots.first’s last direct use."));
    assert!(!svg.contains("slots.first’s original &amp;amp;c"));
    assert!(!svg.contains("slots.second’s original &amp;amp;a"));
    for field in ["slots.first", "slots.second"] {
        assert!(!svg.contains(&format!("{field} to *const String for argument 2")));
    }
}

#[test]
fn pointer_to_a_reference_keeps_the_inner_ampersand() {
    // _14 = &raw const (*(_5.0: &&i32)), eq::<&i32>(move _14, move _15).
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/call_slot_transfers_1898");
    conversion(&svg, "dst.0", "*const &i32", 1, "std::ptr::eq");
    assert!(!svg.contains("dst.0 to *const i32"));
}

#[test]
fn returned_reference_is_converted_after_unwrap() {
    // bb8[10] unwrap moves _21, returns _20. bb9[0] takes its raw
    // address in _19. The call at bb9[6] receives _19, not _21.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_1957_shared_payload_swap");
    for receipt in ["copied", "copied_left", "copied_right"] {
        contains_pair(&svg,"",
            &format!("Rust converts {receipt}.unwrap()’s returned reference to *const String for std::ptr::eq (argument 1)."),
            &format!("Reference from {receipt}.unwrap() as *const String for argument 1 of std::ptr::eq."));
        assert!(!svg.contains(&format!("converts {receipt} to *const String")));
    }
    // The second position still has its own, complete shared interval.
    contains_pair(
        &svg,
        "b@b5_p2@L41:dot:",
        "Rust borrows b immutably until it forms the second raw pointer for std::ptr::eq.",
        "b borrowed immutably until the second raw pointer for std::ptr::eq is ready.",
    );
}

#[test]
fn slice_result_is_a_wide_pointer() {
    // _27 = Vec::<i32>::as_slice(move _28), _26 = &raw const (*_27).
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_call_result_projections");
    contains_pair(
        &svg,
        "",
        "Rust converts v.as_slice()’s returned reference to *const [i32] for std::ptr::eq (argument 1).",
        "Reference from v.as_slice() as *const [i32] for argument 1 of std::ptr::eq.",
    );
    assert!(!svg.contains("v.as_slice() to *const i32"));
}

#[test]
fn first_pointer_survives_indexing_for_the_second() {
    // bb9[5] _16 = &raw const (*_8). bb9[11] indexes values.
    // bb10[3] passes _16 first and _17 second.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_v2_iterator_contents");
    for source in ["first", "second", "middle", "last", "again"] {
        contains_pair(
            &svg,
            &format!("{source}@"),
            &format!("This is the last direct use of the current reference in {source}. Rust passes {source} as *const i32 to std::ptr::eq (argument 1)."),
            &format!("Last direct use of the current reference in {source}. {source} as *const i32 for argument 1 of std::ptr::eq."),
        );
    }
}

#[test]
fn index_result_reborrow_is_distinct_from_receiver_loan() {
    // The compiler's '?15 is live at bb10[1..=2]. bb10[2] forms
    // _17 from *_18. bb10[3] takes the pointer, outside '?15.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_v2_iterator_contents");
    for i in 0..=2 {
        let what = format!("immutable reborrow of values[{i}]");
        contains_pair(
            &svg,
            "values@",
            &format!("{what} to *const i32 for argument 2 of std::ptr::eq."),
            &format!("{what} as *const i32 for argument 2 of std::ptr::eq."),
        );
        assert!(!svg.contains(&format!("{what} to *const i32 for argument 1")));
    }
    assert!(!svg.contains("borrow of values ends when eq returns"));
}

#[test]
fn two_statics_on_one_line_name_their_own_call() {
    // bb6[10..12] and bb7[10..12] take the address of the same
    // static, with distinct reborrows and distinct first arguments.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_return_provenance");
    for first in ["unknown", "custom_result"] {
        contains_pair(&svg,&format!("{first}@"),
            &format!("The last direct use of the current reference in {first} forms the first raw pointer for std::ptr::eq. The reborrow &GLOBAL supplies the second *const i32."),
            &format!("Last direct use of the current reference in {first} for the first raw pointer for std::ptr::eq. Second *const i32 from the reborrow &GLOBAL."));
    }
    assert!(!svg.contains("borrow of GLOBAL ends when eq returns"));
}

#[test]
fn static_array_pointer_uses_the_indexed_reference() {
    // bb1[8] addresses WORDS, _9 = 0_usize. After the bounds check
    // bb2[0] _7 = &raw const (*(*_8)[_9]). No &WORDS borrow here.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_transfer_destinations_tr1");
    contains_pair(
        &svg,
        "result@",
        "Rust converts result, then WORDS[0], to *const str for std::ptr::eq.",
        "First result, then WORDS[0], as *const str for std::ptr::eq.",
    );
    assert!(!svg.contains("then WORDS[1],"));
}

#[test]
fn alternative_addresses_feed_the_same_second_operand() {
    // In aggregate_write the two arms define _28 in bb9[2] and
    // bb10[2]. bb11[1] invokes eq(move _27, move _28).
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_call_holder_review");
    for (test, source) in [
        ("set is true", "gamma"),
        ("set is false", "alpha"),
        ("i == j", "gamma"),
        ("(i == j) is false", "alpha"),
    ] {
        contains_pair(&svg,&format!("{source}@"),
            &format!("When {test}, Rust converts &{source} to *const String for argument 2 of std::ptr::eq."),
            &format!("When {test}, &{source} as *const String for argument 2 of std::ptr::eq."));
    }
    assert!(!svg.contains("When set is true, Rust converts &amp;amp;alpha"));
    assert!(!svg.contains("When set is false, Rust converts &amp;amp;gamma"));
}

#[test]
fn shared_address_passed_to_a_local_function() {
    // bb0[9] borrows place in _7. bb0[10] _6 = &raw const (*_7).
    // bb0[11] raw(move _6) consumes the pointer, not the reference.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_review_value_results");
    conversion(&svg, "&place", "*const i32", 1, "raw");
    assert!(!svg.contains("borrow of place ends when raw returns"));
}

#[test]
fn mutable_pointer_to_a_slot_is_not_the_stored_str() {
    // bb29[21] _138 = &raw mut (*_139), call at [24] receives
    // _138 before _140. Its pointee is an &str, not str.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_closure_review");
    conversion(&svg, "&mut slot", "*mut &str", 1, "read_raw_slot");
    assert!(!svg.contains("to *mut str for argument 1 of read_raw_slot"));
    assert!(!svg.contains("borrow of slot ends when read_raw_slot returns"));
}

#[test]
fn identical_invocations_have_distinct_positions() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "twin_pointers",
        r#"fn compare(a:i32,b:i32) {
    let _ = (std::ptr::eq(&a, &b), std::ptr::eq(&a, &b));
}
"#,
        false,
    );
    // Two written calls, with the same spelling but separate borrows.
    for col in [14, 36] {
        for (source, ordinal) in [("a", "first"), ("b", "second")] {
            let which = format!("{ordinal} raw pointer for std::ptr::eq at column {col}");
            contains_pair(&svg, &format!("{source}@"), &which, &which);
        }
    }
}

#[test]
fn raw_address_of_a_reference_slot_creates_no_borrow() {
    // identity_raw main bb0[10] _4 = &raw mut _3. _3 is x, not *x.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "identity_raw");
    contains_pair(
        &svg,
        "p@",
        "&raw mut x takes the address of x without borrowing it.",
        "&raw mut x takes x’s address without a borrow.",
    );
    assert!(!svg.contains("converts &amp;amp;mut x to"));
}

#[test]
fn raw_addresses_of_manually_drop_are_const_or_mutable() {
    // after_join bb7[3] _11 = &raw const _2. through_raw_pointer
    // bb3[4] _6 = &raw mut _1. Both target the slot as a whole.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "manually_drop_take_paths");
    for (dst, kind, x) in [("addr@", "const", "slot"), ("dst@", "mut", "raw_slot")] {
        contains_pair(
            &svg,
            dst,
            &format!("&raw {kind} {x} takes the address of {x} without borrowing it."),
            &format!("&raw {kind} {x} takes {x}’s address without a borrow."),
        );
    }
}

#[test]
fn direct_reference_coercions_keep_the_source_and_mutability() {
    // RawPtr assignments in main at bb0[7], bb0[22] and bb2[4]
    // follow their respective Ref. There is no u8 pointer cast.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "ref_coerced_to_raw_ptr_1251");
    for (dst, name, ty) in [
        ("p@", "&mut x", "*mut i32"),
        ("q@", "&x", "*const i32"),
        ("r@", "&z", "*const String"),
    ] {
        contains_pair(
            &svg,
            dst,
            &format!("Rust converts {name} to {ty}."),
            &format!("{name} as {ty}."),
        );
    }
    assert!(!svg.contains("then casts that pointer"));
}

#[test]
fn a_second_pointer_cast_keeps_the_intermediate_pointee() {
    // cast_chain bb0[7] creates *const i32. At [8] PtrToPtr
    // reads that address. At [19..20] the first pointee is u32.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "p4_note_review");
    for (name, ty, to) in [
        ("&x", "*const i32", "*const u8"),
        ("&mut y", "*mut u32", "*mut u8"),
    ] {
        contains_pair(
            &svg,
            "",
            &format!("Rust converts {name} to {ty}, then casts that pointer to {to}."),
            &format!("{name} as {ty}, then as {to}."),
        );
    }
    assert!(!svg.contains("converts &amp;amp;x to *const u8"));
}

#[test]
fn a_function_item_becomes_a_pointer_before_its_invocation() {
    // main bb1[2] _2 = shout as fn(String) -> String
    // (PointerCoercion(ReifyFnPointer(Safe), Implicit)).
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "fn_pointer_local_call");
    contains_pair(
        &svg,
        "f@",
        "Rust converts the function shout to this pointer.",
        "Pointer to shout.",
    );
    assert!(!svg.contains("shout moves to f"));
}

#[test]
fn a_raw_argument_and_return_are_separate_pointer_values() {
    // _9 = copy _4. The call moves _9 and initializes _8 on its
    // normal edge. A result type alone does not prove aliasing.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "identity_raw");
    contains_pair(&svg,"p>std::hint::black_box@L6:arrow:",
        "Copy from p to black_box. Here std::hint::black_box takes a *mut &i32 as argument 1 and returns a *mut &i32.",
        "Copy from p to black_box. std::hint::black_box takes *mut &i32 as argument 1 and returns *mut &i32.");
    assert!(!svg.contains("black_box returns a pointer to x"));
    assert!(!svg.contains("black_box takes a *mut i32"));
}

#[test]
fn raw_address_of_a_dereference_is_the_new_write_destination() {
    // bb1[9] _16 = &b, [10] _15 = &(*_16). [12] addresses *m
    // and [13] writes _15 through it. No claim about where m points.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "alias_d_slot_raw");
    contains_pair(
        &svg,
        "m@",
        "Rust forms &raw mut *m and writes &b through that pointer.",
        "Raw pointer &raw mut *m for storing &b.",
    );
    contains_pair(
        &svg,
        "m@",
        "This is the last direct use of the current reference in m.",
        "Last direct use of the current reference in m.",
    );
}

#[test]
fn an_argument_can_be_a_pointer_to_the_function_item() {
    // main bb2[5] _9 = unrelated as for<'a> fn(&'a i32) -> &'a i32
    // The later call to indirect consumes _9 at position 1.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "rv3_return_provenance");
    contains_pair(
        &svg,
        "",
        "Rust converts unrelated to a function pointer for argument 1 of indirect.",
        "Function pointer to unrelated for argument 1 of indirect.",
    );
    assert!(!svg.contains("function pointer for argument 2 of indirect"));
}

#[test]
fn function_pointers_distinguish_the_actual_argument_of_each_call() {
    // main bb7[6] first becomes _17 and bb9[7] second becomes _20.
    // with_else takes seed as its first input both times.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "edition2024/opaque_fork_end_1884");
    for (name, id) in [("first", "a@"), ("second", "b@")] {
        contains_pair(
            &svg,
            id,
            &format!("Rust converts {name} to a function pointer for argument 2 of with_else."),
            &format!("Function pointer to {name} for argument 2 of with_else."),
        );
    }
    assert!(!svg.contains("function pointer for argument 1 of with_else"));
}

#[test]
fn a_copy_of_a_noncapturing_closure_becomes_a_function_pointer() {
    let dir = tempfile::tempdir().unwrap();
    // Reading a static or a const requires no capture. The assignment
    // immediately before ClosureFnPointer copies c, it does not call c.
    let (svg, _) = render_source(
        dir.path(),
        "closure_pointer",
        r#"static BASE: usize = 10;
const STEP: usize = 2;
fn apply_ptr(f: fn(usize) -> usize, x: usize) -> usize { f(x) }
fn main() {
    let c = |x| x + BASE + STEP;
    let _ = apply_ptr(c, 5);
}
"#,
        false,
    );
    contains_pair(
        &svg,
        "c@",
        "Rust converts the copy of c to a function pointer for argument 1 of apply_ptr.",
        "Copy of c as a function pointer for argument 1 of apply_ptr.",
    );
    assert!(!svg.contains("Move from c"));
}

#[test]
fn address_in_a_variant_differs_from_an_address_in_its_tuple() {
    // Some(move _4) and Some(move _4) with _4 = (move _5,).
    // In each body source is &mut i32, still usable after coercion.
    for (name, dest) in [
        ("aggregate_raw_coercion_1657", "that field"),
        ("aggregate_reborrow_1657", "tuple field 0"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (svg, _) = render(dir.path(), name);
        contains_pair(
            &svg,
            "ptr@",
            &format!("Rust converts the reference in source to *const i32 for {dest}."),
            &format!("source as *const i32 for {dest}."),
        );
        assert!(!svg.contains("source to *mut i32 for"));
    }
}

#[test]
fn two_raw_addresses_under_some_keep_their_tuple_positions() {
    // _8 = (move _9, move _10, move _11), followed by Some(move _8).
    // Only _9 and _10 are pointers. The third member is a reference.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "aggregate_operand_loans_1657");
    for (index, addr) in [(0, "&raw const *source"), (1, "&raw mut *raw_parent")] {
        contains_pair(
            &svg,
            "raw_pair@",
            &format!("Tuple field {index} gets {addr}."),
            &format!("{addr} for tuple field {index}."),
        );
    }
    assert!(!svg.contains("Tuple field 2 gets &amp;amp;raw"));
}

#[test]
fn address_coerced_on_the_way_into_a_named_field() {
    // bb1[13] borrows x, [14] addresses *_13 into _12, then
    // [15] puts _12 in field p. This is not the earlier p binding.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "ref_coerced_to_raw_ptr_1251");
    contains_pair(
        &svg,
        "s.p@",
        "Rust converts &mut x to *mut i32 for s.p.",
        "&mut x as *mut i32 for s.p.",
    );
    assert!(!svg.contains("converts &amp;amp;mut x to *const i32 for s.p."));
}

#[test]
fn a_guard_view_is_the_first_input_only_in_its_own_variant() {
    // returned_variants bb13[1] stores the Right payload's guard
    // reference in _22. bb13[5] takes the pointer through **_22.
    // _26 is the distinct loan of b for the second operand.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_call_holder_review");
    contains_pair(&svg, "b@b33_p2@L54:dot:",
        "When Rust matches Right, Rust converts r to *const String for argument 1 of std::ptr::eq. The immutable borrow of b starts here.",
        "When Rust matches Right, r as *const String for argument 1 of std::ptr::eq. b borrowed (immutable).");
    assert!(!svg.contains("When Rust matches Left, Rust converts r"));
    assert!(!svg.contains("r to *const String for argument 2 of std::ptr::eq."));
}

#[test]
fn both_unwrap_calls_after_a_swap_keep_the_receiver_and_result_distinct() {
    // swap_values. On the two normal edges from unwrap, bb4[0] and
    // bb8[0] take addresses through _15 and _23 respectively.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rv3_call_holders");
    for (x, row) in [("first_holder", 70), ("second_holder", 71)] {
        contains_pair(&svg, &format!("{x}>unwrap@L{row}:arrow:copy"),
            &format!("Copy from {x} to unwrap. Rust converts {x}.unwrap()’s returned reference to *const String for std::ptr::eq (argument 1)."),
            &format!("Copy from {x} to unwrap. Reference from {x}.unwrap() as *const String for argument 1 of std::ptr::eq."));
        assert!(!svg.contains(&format!("converts {x} to *const String")));
    }
}

#[test]
fn a_diverging_call_inside_a_closure_still_takes_a_function_pointer() {
    // main's closure. bb0[1] reifies forward as _2. bb0[4..=5]
    // borrows the first upvar and reborrows it into _3. bb1[2]
    // calls opaque(move _2, move _3, move _5) without a normal edge.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "unwind_paths_1884");
    contains_pair(&svg, "slot@b9_p2@L37:dot:",
        "Inside the closure, the mutable borrow of the captured slot starts here. Inside the closure, forward becomes a function pointer for argument 1 of opaque.",
        "Inside the closure, the captured slot borrowed (mutable). Inside the closure, function pointer to forward for argument 1 of opaque.");
    assert!(!svg.contains("function pointer for argument 2 of opaque"));
    assert!(!svg.contains("when opaque returns"));
}

#[test]
fn index_argument_in_a_selected_variant_after_assertions() {
    let d = tempfile::tempdir().unwrap();
    // bb41[2..3] selects Some. bb43[10] borrows the receiver.
    // On the normal return of Index, bb44[1..3] reborrows the
    // element, forms the raw pointer and passes it as argument 2.
    let (svg, _) = render(d.path(), "rv3_v2_reference_contents");
    contains_pair(
        &svg,
        "values@L34:call:",
        "When Rust matches Some, Rust borrows values immutably for values[0]. Rust converts an immutable reborrow of values[0] to *const i32 for argument 2 of std::ptr::eq.",
        "When Rust matches Some, immutable borrow of values for values[0]. An immutable reborrow of values[0] as *const i32 for argument 2 of std::ptr::eq.",
    );

    // The early return is a genuine second way through this function.
    // The variant alone cannot stand in for that additional condition.
    let (conditional, _) = render_source(
        d.path(),
        "pointer_index_bypass",
        r#"fn compare(values: Vec<i32>, run: bool, n: i32) {
    if !run {
        return;
    }
    assert!(n != 0);
    assert!(n != 1);
    assert!(n != 2);
    assert!(n != 3);
    assert!(n != 4);
    if let Some(first) = values.first() {
        assert!(std::ptr::eq(first, &values[0]));
    }
}
"#,
        false,
    );
    contains_pair(
        &conditional,
        "values@",
        "Rust converts an immutable reborrow of values[0] to *const i32 for argument 2 of std::ptr::eq.",
        "An immutable reborrow of values[0] as *const i32 for argument 2 of std::ptr::eq.",
    );
    assert!(!conditional
        .contains("When Rust matches Some, Rust borrows values immutably for values[0]"));
    assert!(
        !conditional.contains("When Rust matches Some, immutable borrow of values for values[0]")
    );
}
