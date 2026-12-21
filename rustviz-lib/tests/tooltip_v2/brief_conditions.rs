//! Check both styles on the same mark. The compiler edits keep the later
//! uses alive, so a successful edit really is legal during that borrow.
use super::{Command, Document, render_source, replay};

fn draw(name: &str, source: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    render_source(dir.path(), name, source, false).0
}

fn check_mark(svg: &str, mark: &str, full: &str, short: &str, reject: &[&str]) {
    let doc = Document::parse(svg).unwrap();
    let mut found = false;
    for n in doc.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|id| id.starts_with(mark))
    }) {
        let explain = n.attribute(replay::TEXT).unwrap();
        let brief = n.attribute(replay::BRIEF).unwrap();
        for wrong in reject {
            assert!(
                !explain.contains(wrong) && !brief.contains(wrong),
                "{mark}: {explain} / {brief}"
            );
        }
        assert!(
            explain.contains(full) && brief.contains(short),
            "{mark}: {explain} / {brief}"
        );
        found = true;
    }
    assert!(found, "missing {mark}");
}

pub(super) fn edit(src: &str, before: &str, after: &str, error: Option<&str>) {
    assert_eq!(src.matches(before).count(), 1);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("edit.rs"), src.replace(before, after)).unwrap();
    let out = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "-Awarnings",
            "--emit=metadata",
            "edit.rs",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.success(), error.is_none(), "{after}: {stderr}");
    if let Some(code) = error {
        assert!(
            stderr.contains(&format!("error[{code}]")),
            "{after}: {stderr}"
        );
    }
}

#[test]
fn two_errs_bypass_both_set_payload_flags() {
    // bb0 sets _20 and _22. On Err/Err, discriminants in bb5 and
    // bb18 go to bb11 without either flag test or either String drop.
    let src = r#"fn unwrap_either(pair: (Result<String, u8>, Result<String, u8>)) -> String {
    let ((Ok(s), Err(_)) | (Err(_), Ok(s))) = pair else {
        return format!("{:?}", pair);
    };
    s
}"#;
    edit(
        src,
        "return format!",
        "if let (Err(a), Err(b)) = pair { let _ = (&pair, a, b); } return format!",
        None,
    );
    edit(
        src,
        "return format!",
        "if let (Ok(x), Ok(y)) = pair { return x + &y; } return format!",
        None,
    );
    edit(
        src,
        "return format!",
        "if let (Ok(x), Ok(y)) = pair { let _ = &pair; return x + &y; } return format!",
        Some("E0382"),
    );
    let svg = draw("either_payload_flags", src);
    for field in ["pair.0", "pair.1"] {
        check_mark(
            &svg,
            &format!("{field}@L3:dot:exit_path_drop"),
            &format!("Rust checks a drop flag before dropping the Ok part of {field}."),
            &format!("The Ok part of {field} dropped only if its flag is set."),
            &["dropped if its flag is set"],
        );
    }
}

#[test]
fn some_needs_the_variant_and_its_own_flag() {
    // Only a successful range test and Some move the payload.
    // The other paths admit both a still-initialized Some and None.
    let src = r#"fn take_digit(code: u8, opt: Option<String>) -> usize {
    if let 1..=9 = code && let Some(s) = opt {
        s.len()
    } else {
        0
    }
}"#;
    edit(src, "        0", "        let _ = &opt; 0", None);
    edit(src, "s.len()", "let _ = &opt; s.len()", Some("E0382"));
    let svg = draw("range_some_flag", src);
    check_mark(
        &svg,
        "opt@L7:dot:",
        "Rust checks the variant of opt",
        "Rust checks the variant of opt. The String in opt dropped only if its flag is set.",
        &["dropped if its flag is set", "determines what is dropped"],
    );
}

#[test]
fn owned_cell_can_change_during_an_immutable_borrow() {
    let src = r#"use std::cell::Cell;
fn f(c: Cell<i32>) -> i32 {
    let r = &c;
    c.set(5);
    r.get()
}"#;
    edit(src, "c.set(5);", "r.set(2); c.set(5);", None);
    let writable = src.replace("f(c:", "f(mut c:");
    edit(&writable, "c.set(5);", "c = Cell::new(5);", Some("E0506"));
    edit(&writable, "c.set(5);", "let _ = &mut c;", Some("E0502"));
    edit(&writable, "c.set(5);", "drop(c);", Some("E0505"));
    let svg = draw("owned_cell", src);
    for mark in ["c@L3-4:line:", "c@L4-5:line:"] {
        check_mark(
            &svg,
            mark,
            "This borrow allows reads and calls through &amp;c. You can’t move c, assign to it or borrow it mutably.",
            "c is borrowed immutably through r. No move, assignment or mutable borrow.",
            &["read-only", "Read-only", "can’t change"],
        );
    }
}

#[test]
fn cell_borrowed_by_a_struct_still_accepts_set() {
    let src = r#"use std::cell::Cell;
struct Reader<'a> { marker: &'a Cell<u8> }
fn main() {
    let marker = Cell::new(0);
    let r = Reader { marker: &marker };
    marker.set(1);
    let _ = r.marker.get();
}"#;
    edit(
        src,
        "marker.set(1);",
        "marker.set(1); r.marker.set(2);",
        None,
    );
    edit(
        &src.replace("let marker", "let mut marker"),
        "marker.set(1);",
        "let _ = &mut marker;",
        Some("E0502"),
    );
    let svg = draw("reader_cell", src);
    check_mark(
        &svg,
        "marker@L5-6:line:",
        "marker is borrowed immutably through r.",
        "marker is borrowed immutably through r. No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn refcell_guard_does_not_ban_interior_changes_statically() {
    let src = r#"use std::cell::{Ref, RefCell};
struct Reader<'a> { guard: Ref<'a, String> }
fn main() {
    let cell = RefCell::new(String::from("data"));
    let r = Reader { guard: cell.borrow() };
    let _len = r.guard.len();
    drop(r);
    cell.borrow_mut().push('!');
}"#;
    // Both calls type-check. Whether a dynamic borrow succeeds is separate.
    edit(
        src,
        "drop(r);",
        "let _ = cell.try_borrow_mut(); drop(r);",
        None,
    );
    edit(
        src,
        "drop(r);",
        "cell.replace(String::new()); drop(r);",
        None,
    );
    edit(
        &src.replace("let cell", "let mut cell"),
        "drop(r);",
        "cell = RefCell::new(String::new()); drop(r);",
        Some("E0506"),
    );
    let svg = draw("refcell_guard", src);
    check_mark(
        &svg,
        "cell@L5-7:line:",
        "cell is borrowed immutably through r.",
        "cell is borrowed immutably through r. No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn guarded_field_move_prevents_only_whole_use_at_the_join() {
    let src = r#"struct Job { name: String, notes: String, priority: u8 }
fn f(job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if priority > 5 => Some(name),
        _ => None,
    };
    (taken, job.notes.len())
}"#;
    edit(
        src,
        "    (taken,",
        "    let _ = (&job.notes, job.priority); (taken,",
        None,
    );
    for operand in ["&job", "&job.name"] {
        edit(
            src,
            "    (taken,",
            &format!("    let _ = {operand}; (taken,"),
            Some("E0382"),
        );
    }
    let svg = draw("job_partial_join", src);
    check_mark(
        &svg,
        "job@L6:dot:branch_join",
        "fully initialized, so you can’t use it as a whole",
        "job isn’t fully initialized on every path. No whole use.",
        &["job isn’t initialized on every path"],
    );
    check_mark(
        &svg,
        "job.name@L6:dot:branch_join",
        "job.name may have been moved out",
        "because of a possible move",
        &[],
    );
}

#[test]
fn a_whole_value_may_never_have_been_initialized() {
    let src = r#"struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}
fn build(pre_init: bool) -> Guard {
    let mut g;
    if pre_init {
        g = Guard(1);
    }
    g = Guard(2);
    g
}"#;
    edit(
        src,
        "g = Guard(2);",
        "let _ = &g; g = Guard(2);",
        Some("E0381"),
    );
    edit(src, "g = Guard(2);", "g = Guard(2); let _ = &g;", None);
    let svg = draw("maybe_never_initialized", src);
    check_mark(
        &svg,
        "g@L9:dot:branch_join",
        "only some incoming paths leave g fully initialized",
        "g isn’t initialized on every path. No whole use.",
        &["possible move", "may have moved"],
    );
}

#[test]
fn nested_match_preserves_the_unmoved_sibling() {
    let src = r#"struct Box2 { left: String, right: String }
fn maybe_steal(b: Box2, a: bool, c: bool) -> (Option<String>, String) {
    let stolen = match a {
        true => match c {
            true => Some(b.left),
            false => None,
        },
        false => None,
    };
    (stolen, b.right)
}"#;
    edit(src, "    (stolen,", "    let _ = &b.right; (stolen,", None);
    edit(
        src,
        "    (stolen,",
        "    let _ = &b; (stolen,",
        Some("E0382"),
    );
    let svg = draw("nested_partial_join", src);
    check_mark(
        &svg,
        "b@L9:dot:branch_join",
        "leave b fully initialized",
        "b isn’t fully initialized on every path. No whole use.",
        &["b isn’t initialized on every path"],
    );
}

#[test]
fn moves_of_the_result_or_its_only_field_leave_nothing_to_drop() {
    // The remaining Drop(_1) in the elaborated MIR is behind TWO tests.
    // Ok clears the whole-value flag. Err bypasses the drop by tag.
    let src = r#"fn f(r: Result<String, String>) -> String {
    match r {
        Ok(_) => r.unwrap(),
        Err(e) => e,
    }
}"#;
    edit(
        src,
        "r.unwrap()",
        "{ let x = r.unwrap(); let _ = &r; x }",
        Some("E0382"),
    );
    edit(src, "=> e,", "=> { let _ = &r; e },", Some("E0382"));
    let svg = draw("result_mixed_moves", src);
    check_mark(
        &svg,
        "r@L6:dot:owner_go_out_of_scope",
        "There’s nothing left in r to drop.",
        "Nothing to drop in r here.",
        &["depends on its variant", "depends on the variant"],
    );
    // If Ok keeps its payload, its String still needs dropping.
    let keep = draw(
        "result_keeps_ok",
        &src.replace("r.unwrap()", "String::new()"),
    );
    check_mark(
        &keep,
        "r@L6:dot:owner_go_out_of_scope",
        "Rust drops r here if r is Ok.",
        "Rust drops r here if r is Ok.",
        &["nothing left in r to drop", "Nothing to drop in r here."],
    );
}

#[test]
fn earlier_mutable_pattern_does_not_undo_the_later_moves() {
    let src = r#"fn f(mut r: Result<String, String>) -> String {
    match r {
        Ok(ref mut a) => {
            a.clear();
            r.unwrap()
        }
        Err(b) => b
    }
}"#;
    edit(src, "r.unwrap()", "let _ = &r; r.unwrap()", None);
    edit(
        src,
        "r.unwrap()",
        "let x = r.unwrap(); let _ = &r; x",
        Some("E0382"),
    );
    edit(src, "=> b", "=> { let _ = &r; b }", Some("E0382"));
    let svg = draw("result_mut_pattern", src);
    check_mark(
        &svg,
        "r@L9:dot:owner_go_out_of_scope",
        "There’s nothing left in r to drop.",
        "Nothing to drop in r here.",
        &["depends on its variant", "depends on the variant"],
    );
}

#[test]
fn empty_boxed_enum_keeps_its_allocation_drop() {
    // Rustc moves *inner in the catch-all arm and the only field of
    // Neg in the other. bb22 and bb21 bypass bb20. Both paths reach
    // bb19, which still runs the destructor of the enclosing Box.
    let src = include_str!("../../../rustviz-plugin/tests/vfix14c_nc14_expr_tree_eval.rs");
    edit(
        src,
        "=> simplify(*x),",
        "=> { let _ = &*inner; simplify(*x) },",
        Some("E0382"),
    );
    edit(
        src,
        "=> Expr::Neg(Box::new(simplify(other))),",
        "=> { let _ = &*inner; Expr::Neg(Box::new(simplify(other))) },",
        Some("E0382"),
    );
    edit(
        src,
        "=> simplify(*x),",
        "=> { let _ = &*x; simplify(*x) },",
        None,
    );
    let svg = draw("boxed_enum_empty", src);
    let mark = "inner@L18:dot:branch_join+owner_go_out_of_scope";
    check_mark(
        &svg,
        mark,
        "There’s nothing left in *inner to drop.",
        "Nothing to drop in *inner here.",
        &["depends on its variant", "depends on the variant"],
    );
    check_mark(
        &svg,
        mark,
        "Rust runs the Box destructor for inner here.",
        "Box destructor for inner runs.",
        &["Nothing to drop in inner here."],
    );
}

#[test]
fn a_copyable_wrapper_can_reach_a_cell() {
    let src = r#"use std::cell::Cell;
#[derive(Clone, Copy)]
struct Handle<'a>(&'a Cell<i32>);
fn f<T: Copy>(h: T, work: fn(T)) {
    let r = &h;
    work(h);
    work(*r);
}
fn example() {
    f(Handle(&Cell::new(0)), |alias| alias.0.set(1));
}"#;
    edit(src, "work(h);", "let duplicate = h; work(duplicate);", None);
    edit(src, "work(h);", "work(*r); work(h);", None);
    edit(
        &src.replace("(h: T", "(mut h: T"),
        "work(h);",
        "h = *r; work(h);",
        Some("E0506"),
    );
    edit(
        &src.replace("(h: T", "(mut h: T"),
        "work(h);",
        "let _ = &mut h; work(h);",
        Some("E0502"),
    );
    let svg = draw("copy_cell_handle", src);
    check_mark(
        &svg,
        "h@L5-",
        "This borrow allows reads, copies and calls through &amp;h. You can’t assign to h or borrow it mutably.",
        "Copies allowed. No assignment or mutable borrow.",
        &["read-only", "Read-only", "No move,"],
    );
}

#[test]
fn an_unknown_type_does_not_prove_read_only() {
    let src = r#"fn f<T>(value: T, update: fn(&T)) -> T {
    let r = &value;
    update(&value);
    update(r);
    value
}
fn example() {
    let _ = f(std::cell::Cell::new(0), |c| c.set(1));
}"#;
    edit(src, "update(&value);", "update(r); update(&value);", None);
    edit(src, "update(&value);", "drop(value);", Some("E0505"));
    let writable = src.replace("(value: T", "(mut value: T");
    edit(&writable, "update(&value);", "let _ = &mut value;", Some("E0502"));
    edit(
        &writable.replace("mut value: T", "mut value: T, other: T")
            .replace("let _ = f(", "let _ = f(std::cell::Cell::new(1), "),
        "update(&value);",
        "value = other;",
        Some("E0506"),
    );
    let svg = draw("opaque_shared_borrow", src);
    check_mark(
        &svg,
        "value@L2-",
        "This borrow allows reads and calls through &amp;value. You can’t move value, assign to it or borrow it mutably.",
        "No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn simultaneous_shared_borrows_keep_their_holders_and_allow_set() {
    let src = r#"use std::cell::Cell;
fn f(x: Cell<i32>) -> i32 {
    let first = &x;
    let second = &x;
    let third = &x;
    x.set(6);
    first.get() + second.get() + third.get()
}"#;
    edit(src, "x.set(6);", "first.set(1); x.set(6);", None);
    edit(src, "x.set(6);", "drop(x);", Some("E0505"));
    let svg = draw("three_cell_loans", src);
    for (line, who) in [
        (3, "first"),
        (4, "first and second"),
        (5, "first, second and third"),
    ] {
        let start = format!("x is borrowed immutably through {who}.");
        check_mark(
            &svg,
            &format!("x@L{line}-"),
            &start,
            &format!("{start} No move, assignment or mutable borrow."),
            &["read-only", "Read-only"],
        );
    }
}

#[test]
fn atomic_store_is_legal_through_a_shared_pointer() {
    let src = r#"use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
fn f(x: Arc<AtomicU32>) -> u32 {
    let r = &x;
    x.store(6, Ordering::SeqCst);
    r.load(Ordering::SeqCst)
}"#;
    edit(
        src,
        "x.store",
        "r.store(1, Ordering::SeqCst); x.store",
        None,
    );
    edit(src, "x.store", "drop(x); x.store", Some("E0505"));
    let svg = draw("shared_atomic", src);
    check_mark(
        &svg,
        "x@L4-",
        "x is borrowed immutably through r.",
        "No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn the_compiler_identifies_string_even_when_a_local_type_shares_its_name() {
    let src = r#"use std::cell::Cell;
struct String(Cell<i32>);
fn read(x: String) -> i32 {
    let r = &x;
    x.0.set(7);
    r.0.get()
}
fn size(s: std::string::String) -> usize {
    let text = &s;
    s.len() + text.len()
}"#;
    edit(src, "x.0.set(7)", "r.0.set(6); x.0.set(7)", None);
    edit(src, "x.0.set(7)", "drop(x)", Some("E0505"));
    edit(
        &src.replace("size(s:", "size(mut s:"),
        "s.len() +",
        "s.clear(); s.len() +",
        Some("E0502"),
    );
    let svg = draw("string_identity", src);
    check_mark(
        &svg,
        "x@L4-",
        "x is borrowed immutably through r.",
        "No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
    check_mark(
        &svg,
        "s@L9-",
        "s is borrowed immutably through text.",
        "s is read-only while borrowed through text.",
        &[],
    );
}

#[test]
fn the_remaining_field_must_need_no_drop() {
    // In take, bb2 moves q, clearing the root flag. On the other
    // route bb3 moves only Text.0. The tag at bb8 skips bb7 because
    // Text.1 is a u8. With String in that slot bb7 drops the sibling.
    let src = r#"enum Choice { Text(String, u8), Other(String) }
impl Choice {
    fn consume(self) -> String {
        match self { Choice::Text(s, _) | Choice::Other(s) => s }
    }
}
fn take(q: Choice) -> String {
    match q {
        Choice::Text(first, _) => first,
        Choice::Other(_) => q.consume(),
    }
}"#;
    edit(src, "=> first,", "=> { let _ = &q; first },", Some("E0382"));
    let svg = draw("dropless_sibling", src);
    check_mark(
        &svg,
        "q@L12:dot:owner_go_out_of_scope",
        "There’s nothing left in q to drop.",
        "Nothing to drop in q here.",
        &["depends on", "requires a variant check"],
    );
    let other = src.replace("Text(String, u8)", "Text(String, String)");
    let svg = draw("droppable_sibling", &other);
    check_mark(
        &svg,
        "q@L12:dot:owner_go_out_of_scope",
        "Rust must check the variant before dropping q.",
        "Dropping q requires a variant check.",
        &["nothing left", "Nothing to drop"],
    );
}

#[test]
fn a_new_value_after_the_moves_can_still_be_dropped() {
    // The refill route writes r in bb13 before the next flag check.
    // Both payloads of the original value have been accounted for.
    let src = r#"fn f(mut r: Result<String, String>, refill: bool) -> String {
    let old = match r {
        Ok(_) => r.unwrap(),
        Err(e) => e,
    };
    if refill {
        r = Err(String::from("new"));
    }
    old
}"#;
    edit(src, "    old\n", "    let _ = &r; old\n", Some("E0382"));
    edit(src, "from(\"new\"));", "from(\"new\")); let _ = &r;", None);
    let svg = draw("mixed_then_refilled", src);
    check_mark(
        &svg,
        "r@L10:dot:owner_go_out_of_scope",
        "Rust must check the variant before dropping r.",
        "Dropping r requires a variant check. The Err part of r dropped only if its flag is set.",
        &[
            "nothing left",
            "Nothing to drop",
            "dropped if its flag is set.",
        ],
    );
}

#[test]
fn a_nested_borrow_with_a_region_variable_still_allows_set() {
    let src = r#"use std::cell::Cell;
struct Nested<'a> {
    c: Box<Box<Box<Box<Box<Box<Box<Box<Box<&'a Cell<i32>>>>>>>>>>,
}
fn f(x: Nested<'_>) -> i32 {
    let r = &x;
    x.c.set(6);
    r.c.get()
}"#;
    edit(src, "x.c.set(6);", "r.c.set(1); x.c.set(6);", None);
    edit(src, "x.c.set(6);", "drop(x);", Some("E0505"));
    let svg = draw("borrowed_nested_cell", src);
    check_mark(
        &svg,
        "x@L6-8:line:partial_privilege",
        "x is borrowed immutably through r.",
        "No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn two_empty_options_skip_both_payload_drops() {
    // The None/None route keeps _9 and _10 set. bb17 and bb14
    // bypass both flag tests and the two payload destructors.
    let src = r#"pub fn g(p: (Option<String>, Option<String>)) -> String {
    let ((Some(s), None) | (None, Some(s))) = p else {
        return String::new();
    };
    s
}
"#;
    edit(
        src,
        "return String::new();",
        "if let (None, None) = p { let _ = &p; } return String::new();",
        None,
    );
    edit(src, "    s\n", "    let _ = &p; s\n", Some("E0382"));
    let svg = draw("option_pair_flags", src);
    for field in ["p.0", "p.1"] {
        check_mark(
            &svg,
            &format!("{field}@L3:dot:exit_path_drop"),
            &format!("Rust checks a drop flag before dropping the String in {field}."),
            &format!("The String in {field} dropped only if its flag is set."),
            &["dropped if its flag is set"],
        );
    }
}

#[test]
fn refcell_can_lend_its_vec_while_r_borrows_the_cell() {
    let src = r#"use std::cell::RefCell;
pub fn f(c: RefCell<Vec<i32>>) -> usize {
    let r = &c;
    c.borrow_mut().push(1);
    r.borrow().len()
}
"#;
    edit(
        src,
        "c.borrow_mut().push(1);",
        "c.borrow_mut().push(1); drop(c);",
        Some("E0505"),
    );
    let svg = draw("sc05", src);
    for mark in [
        "c@L3-4:line:partial_privilege",
        "c@L4-5:line:partial_privilege",
    ] {
        check_mark(
            &svg,
            mark,
            "c is borrowed immutably through r.",
            "c is borrowed immutably through r. No move, assignment or mutable borrow.",
            &["read-only", "Read-only", "can’t change"],
        );
    }
}

#[test]
fn a_local_cell_can_be_updated_between_shared_uses() {
    let src = r#"use std::cell::Cell;
pub fn f() -> i32 {
    let c = Cell::new(1);
    let r = &c;
    c.set(2);
    r.get()
}
"#;
    edit(src, "c.set(2);", "drop(c);", Some("E0505"));
    let svg = draw("sc08", src);
    for mark in [
        "c@L4-5:line:partial_privilege",
        "c@L5-6:line:partial_privilege",
    ] {
        check_mark(
            &svg,
            mark,
            "c is borrowed immutably through r.",
            "c is borrowed immutably through r. No move, assignment or mutable borrow.",
            &["read-only", "Read-only", "can’t change"],
        );
    }
}

#[test]
fn a_refmut_can_update_the_borrowed_cells_contents() {
    let src = r#"use std::cell::RefCell;
fn main() {
    let cell = RefCell::new(vec![1, 2]);
    let mut guard = cell.borrow_mut();
    guard.push(3);
    drop(guard);
    let view = cell.borrow();
    println!("{}", view.len());
}
"#;
    edit(src, "guard.push(3);", "drop(cell);", Some("E0505"));
    let svg = draw("u02", src);
    check_mark(
        &svg,
        "cell@L4-6:line:partial_privilege",
        "cell is borrowed immutably through guard.",
        "cell is borrowed immutably through guard. No move, assignment or mutable borrow.",
        &["read-only", "Read-only", "can’t change"],
    );
    check_mark(
        &svg,
        "cell@L7-9:line:partial_privilege",
        "cell is borrowed immutably.",
        "cell is borrowed immutably. No move, assignment or mutable borrow.",
        &["read-only", "Read-only", "can’t change", "through guard"],
    );
}

#[test]
fn a_deep_pointer_does_not_certify_read_only() {
    let src = r#"use std::cell::Cell;
fn f(x: Box<Box<Box<Box<Box<Box<Box<Box<Box<Cell<i32>>>>>>>>>>) -> i32 {
    let r = &x;
    x.set(6);
    r.get()
}"#;
    edit(src, "x.set(6);", "r.set(1); x.set(6);", None);
    edit(src, "x.set(6);", "drop(x);", Some("E0505"));
    let svg = draw("nested_cell", src);
    check_mark(
        &svg,
        "x@L3-",
        "x is borrowed immutably through r.",
        "No move, assignment or mutable borrow.",
        &["read-only", "Read-only"],
    );
}

#[test]
fn borrowed_referent_still_accepts_cell_set() {
    let src = r#"use std::cell::Cell;
fn f(c: &mut Cell<i32>) -> i32 {
    let r = &*c;
    c.set(5);
    r.get()
}"#;
    edit(src, "c.set(5);", "c.set(11); c.set(5);", None);
    edit(
        src,
        "c.set(5);",
        "*c = Cell::new(11); c.set(5);",
        Some("E0506"),
    );
    edit(
        src,
        "c.set(5);",
        "let _ = &mut *c; c.set(5);",
        Some("E0502"),
    );
    let svg = draw("reborrow_cell", src);
    for line in [3, 4] {
        check_mark(
            &svg,
            &format!("c@L{line}-{}:line:partial_privilege", line + 1),
            "*c is immutably borrowed here. You can’t assign to *c or borrow it mutably.",
            "*c is immutably borrowed. No assignment to *c or mutable borrow of *c.",
            &["can’t change", "read-only"],
        );
    }
}

#[test]
fn borrowed_referent_still_accepts_refcell_borrow_mut() {
    let src = r#"use std::cell::RefCell;
fn f(c: &mut RefCell<String>) {
    let r = &*c;
    c.borrow_mut().clear();
    drop(r);
}"#;
    edit(
        src,
        "drop(r);",
        "let _ = c.try_borrow_mut(); drop(r);",
        None,
    );
    edit(
        src,
        "drop(r);",
        "*c = RefCell::new(String::new()); drop(r);",
        Some("E0506"),
    );
    let svg = draw("reborrow_refcell", src);
    for line in [3, 4] {
        check_mark(
            &svg,
            &format!("c@L{line}-{}:line:partial_privilege", line + 1),
            "*c is immutably borrowed here. You can’t assign to *c or borrow it mutably.",
            "*c is immutably borrowed. No assignment to *c or mutable borrow of *c.",
            &["can’t change", "read-only"],
        );
    }
}

#[test]
fn a_borrowed_cell_field_keeps_its_own_restrictions() {
    let src = r#"use std::cell::Cell;
struct S { n: Cell<i32> }
fn f(s: S) -> i32 {
    let r = &s.n;
    s.n.set(5);
    r.get()
}"#;
    edit(src, "s.n.set(5);", "s.n.set(11); s.n.set(5);", None);
    edit(src, "s.n.set(5);", "drop(s);", Some("E0505"));
    let writable = src.replace("f(s:", "f(mut s:");
    edit(
        &writable,
        "s.n.set(5);",
        "s.n = Cell::new(11);",
        Some("E0506"),
    );
    edit(&writable, "s.n.set(5);", "let _ = &mut s.n;", Some("E0502"));
    let svg = draw("field_cell", src);
    check_mark(
        &svg,
        "s@L4-6:line:",
        "move s as a whole, assign to s.n or borrow s.n mutably.",
        "move all of s, assign to s.n or borrow s.n mutably.",
        &["change s.n", "read-only"],
    );
    for line in [4, 5] {
        check_mark(
            &svg,
            &format!("s.n@L{line}-"),
            "move s.n, assign to it or borrow it mutably.",
            "move s.n, assign to it or borrow it mutably.",
            &["change it", "read-only"],
        );
    }
}

#[test]
fn a_copy_field_constraint_does_not_ban_copying_or_cell_set() {
    let src = r#"use std::cell::Cell;
#[derive(Clone, Copy)]
struct Handle<'a>(&'a Cell<i32>);
fn f(h: Handle<'_>) -> i32 {
    let r = &h;
    let duplicate = h;
    duplicate.0.set(1);
    r.0.get()
}"#;
    edit(
        src,
        "duplicate.0.set(1);",
        "h.0.set(2); duplicate.0.set(1);",
        None,
    );
    edit(
        &src.replace("f(h:", "f(mut h:"),
        "let duplicate = h;",
        "let _ = &mut h; let duplicate = h;",
        Some("E0502"),
    );
    let svg = draw("copy_handle_constraint", src);
    check_mark(
        &svg,
        "h@L5-",
        "you can’t assign to h or borrow it mutably.",
        "you can’t assign to h or borrow it mutably.",
        &["change h", "read-only", "move h"],
    );
}

#[test]
fn shared_cell_access_allows_calls_but_blocks_move_assignment_and_mutable_borrow() {
    let src = r#"use std::cell::Cell;
pub fn example() {
    let mut c = Cell::new(1);
    let r = &c;
    r.set(2);
    println!("{}", c.get());
    println!("{}", r.get());
}"#;
    edit(src, "r.set(2);", "c.set(5); r.set(2);", None);
    edit(src, "r.set(2);", "drop(c); r.set(2);", Some("E0505"));
    edit(src, "r.set(2);", "c = Cell::new(5); r.set(2);", Some("E0506"));
    edit(src, "r.set(2);", "let _ = &mut c; r.set(2);", Some("E0502"));
    let svg = draw("cell_access", src);
    check_mark(
        &svg,
        "c@L4-",
        "c is borrowed immutably through r. This borrow allows reads and calls through &amp;c. You can’t move c, assign to it or borrow it mutably.",
        "c is borrowed immutably through r. No move, assignment or mutable borrow.",
        &["read-only", "Read-only", "can’t change", "You can read c, but"],
    );
}
