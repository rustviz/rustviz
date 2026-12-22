//! Check both visible styles on the scope dot. Also compile the edits
//! that distinguish an in-scope binding from a reserved MIR slot.
use super::*;

pub(super) fn probe(src: &str, error: Option<&str>) {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("probe.rs"), src).unwrap();
    let out = Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=metadata",
            "-Awarnings",
            "probe.rs",
        ])
        .current_dir(d.path())
        .output()
        .unwrap();
    let log = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.success(), error.is_none(), "{src}\n{log}");
    if let Some(code) = error {
        assert!(log.contains(&format!("error[{code}]")), "{src}\n{log}");
    }
}

fn book(name: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../rustviz-plugin/tests/book")
            .join(format!("{name}.rs")),
    )
    .unwrap()
}

fn on_dot(svg: &str, mark: &str, full: &str, short: &str, reject: &[&str]) {
    let doc = Document::parse(svg).unwrap();
    let mut found = false;
    for dot in doc.descendants().filter(|d| {
        d.attribute("data-rv-id")
            .is_some_and(|id| id.starts_with(mark))
    }) {
        let (Some(e), Some(b)) = (dot.attribute(replay::TEXT), dot.attribute(replay::BRIEF)) else {
            continue;
        };
        for wrong in reject {
            assert!(
                !e.contains(wrong) && !b.contains(wrong),
                "{mark}: {e} / {b}"
            );
        }
        found |= e.contains(full) && b.contains(short);
    }
    assert!(found, "{mark} missing {full} / {short}");
}

#[test]
fn question_returns_do_not_share_a_binding_history() {
    // Both residuals reach bb16[0] StorageDead(_3). Only the
    // second has passed bb5[2] _3 = copy _11 on the real CFG.
    let src = book("x15_question_in_main_style");
    for (old, new, error) in [
        (
            "a.parse()?",
            "{ let r = a.parse(); let _ = &x; r }?",
            Some("E0425"),
        ),
        ("b.parse()?", "{ let r = b.parse(); let _ = &x; r }?", None),
        (
            "a.parse()?",
            "match a.parse() { Ok(n) => n, Err(e) => { let _ = &x; return Err(e); } }",
            Some("E0425"),
        ),
        (
            "b.parse()?",
            "match b.parse() { Ok(n) => n, Err(e) => { let _ = &x; return Err(e); } }",
            None,
        ),
    ] {
        assert_eq!(src.matches(old).count(), 1);
        probe(&src.replace(old, new), error);
    }
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "scope_x15", &src, false);
    let first = "When L4’s ? takes the early exit, x isn’t in scope yet.";
    on_dot(
        &svg,
        "x@L7:dot:",
        first,
        first,
        &["the scope for x ends", "end of scope for x", "L4 or L5"],
    );
    on_dot(
        &svg,
        "x@L7:dot:",
        "When L5’s ? takes the early exit, x goes out of scope.",
        "When L5’s ? takes the early exit, x goes out of scope.",
        &[],
    );
    let exit = "When ? takes the early exit, x goes out of scope.";
    on_dot(
        &svg,
        "x@L5:dot:exit_path_scope_end",
        exit,
        exit,
        &["drops", "L4", "isn’t in scope"],
    );
    for n in Document::parse(&svg).unwrap().descendants().filter(|n| {
        n.attribute("data-rv-id").is_some_and(|id| id.starts_with("x@L4:dot:"))
    }) {
        for attr in [replay::TEXT, replay::BRIEF] {
            assert!(!n.attribute(attr).unwrap_or_default().contains("goes out of scope"));
        }
    }
    on_dot(
        &svg,
        "x@L7:dot:",
        "After two ? operations succeed, x goes out of scope.",
        "After two ? operations succeed, x leaves scope.",
        &[],
    );
}

#[test]
fn question_then_return_of_the_bound_value() {
    let src = r#"fn first(a: Option<String>) -> Option<String> {
    let fb = a?;
    return Some(fb);
}
"#;
    // The String is moved on the second return. Its binding still
    // leaves scope there. The first return never reached the binding.
    probe(&src.replace("a?", "{ let _ = &fb; a }?"), Some("E0425"));
    probe(&src.replace("return", "let _ = &fb; return"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "return_fb", src, false);
    on_dot(
        &svg,
        "fb@L4:dot:",
        "When ? returns early on L2, Rust hasn’t bound fb yet. On return at L3, fb goes out of scope.",
        "When ? returns early on L2, Rust hasn’t bound fb yet. On return at L3, fb leaves scope.",
        &[
            "the scope for fb ends",
            "end of scope for fb",
            "Its resource is dropped.",
        ],
    );
}

#[test]
fn explicit_exit_inside_the_initializer() {
    let src = r#"fn stop(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    let x = match a {
        Some(n) => n,
        None => return None,
    };
    let y = b?;
    Some(x + y)
}
"#;
    probe(
        &src.replace("return None", "{ let _ = &x; return None }"),
        Some("E0425"),
    );
    probe(&src.replace("let y", "let _ = &x; let y"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "return_let", src, false);
    on_dot(
        &svg,
        "x@L8:dot:",
        "On the return at L4, Rust hasn’t bound x yet. When ? returns early on L6, x goes out of scope.",
        "On the return at L4, Rust hasn’t bound x yet. When ? returns early on L6, x leaves scope.",
        &["the scope for x ends", "end of scope for x"],
    );
}

#[test]
fn multiple_residuals_preserve_their_own_scope() {
    // _4 is bound by the Continue arm on L41. All three later
    // residuals are inside its scope. In contrast let y; on L43
    // already binds the name before the assignment on L44.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "known_bugs/1699_try_projected_place");
    on_dot(
        &svg,
        "x@L47:dot:",
        "When ? returns early on L41, Rust hasn’t bound x yet. When ? returns early on L44, L45, or L46, x goes out of scope.",
        "When ? returns early on L41, Rust hasn’t bound x yet. When ? returns early on L44, L45, or L46, x leaves scope.",
        &["the scope for x ends", "end of scope for x"],
    );
    assert!(!svg.contains("hasn’t bound y"));
}

#[test]
fn two_question_marks_on_one_line_use_the_initializer() {
    let src = r#"fn both(a: Option<i32>, b: Option<i32>) -> Option<i32> {
    let x = a?; let y = b?;
    Some(x + y)
}
"#;
    probe(&src.replace("a?", "{ let _ = &x; a }?"), Some("E0425"));
    probe(&src.replace("b?", "{ let _ = &x; b }?"), None);
    // A declared but uninitialized x has a different rustc verdict.
    probe(
        &src.replace("let x = a?", "let x; x = { let _ = &x; a }?"),
        Some("E0381"),
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "same_row", src, false);
    let words = "When ? returns early on L2, Rust skips binding x if it’s still evaluating x’s initializer. Otherwise x leaves scope.";
    on_dot(
        &svg,
        "x@L2:dot:",
        words,
        words,
        &["the scope for x ends", "end of scope for x"],
    );
}

fn enum_dot(svg: &str, mark: &str, subject: &str, detail: &str) {
    let words = format!("{subject} goes out of scope. {detail}");
    on_dot(
        svg,
        mark,
        &words,
        &words,
        &[
            "Its value", "Value dropped", "Nothing to drop", "Rust skips",
            "Its resource is dropped.", "Resource dropped.",
        ],
    );
}

fn custom_dot(svg: &str, mark: &str, subject: &str, detail: &str) {
    on_dot(
        svg,
        mark,
        &format!("{subject} goes out of scope. Its resource is dropped. {detail}"),
        &format!("{subject} goes out of scope. Resource dropped. {detail}"),
        &["Its value", "Value dropped", "Nothing to drop", "Rust skips"],
    );
}

fn resource(svg: &str, mark: &str, subject: &str) {
    on_dot(
        svg,
        mark,
        &format!("{subject} goes out of scope. Its resource is dropped."),
        &format!("{subject} goes out of scope. Resource dropped."),
        &["no fields to drop", "No field of", "Value dropped."],
    );
}

#[test]
fn unit_variant_still_has_a_drop() {
    let src = "enum E { Empty, Full(String) }\nfn f() {\n    let q = E::Empty;\n}\n";
    // A real MIR drop, but rustc rejects even a one-field pattern.
    probe(
        &src.replace(
            "E::Empty;",
            "E::Empty; let E::Empty(s) = q else { return };",
        ),
        Some("E0532"),
    );
    probe(&src.replace("E::Empty;", "E::Empty; drop(q);"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "quit_only", src, false);
    enum_dot(&svg, "q@L4:dot:", "q", "Empty has no fields to drop.");
}

#[test]
fn message_quit_and_write_do_not_have_the_same_fields() {
    let src = book("c6_11_enum_method");
    assert_eq!(src.matches("q.call();").count(), 1);
    for (pat, err) in [
        ("let Message::Quit = q else { return }; drop(q);", None),
        ("let Message::Quit(s) = q else { return };", Some("E0532")),
    ] {
        probe(&src.replace("q.call();", &format!("q.call(); {pat}")), err);
    }
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "quit", &src, false);
    resource(&svg, "m@L20:dot:", "m");
    enum_dot(&svg, "q@L20:dot:", "q", "Quit has no fields to drop.");
}

#[test]
fn moved_enum_with_four_byte_fields() {
    let src = book("c6_01_enum_data");
    assert_eq!(src.matches("let _b = loopback;").count(), 1);
    probe(&src.replace("let _b = loopback;",
        "let _b = loopback; if let IpAddr::V4(a,b,c,d) = _a { let _: (u8,u8,u8,u8) = (a,b,c,d); } drop(_a);"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "ip", &src, false);
    resource(&svg, "_b@L11:dot:", "_b");
    enum_dot(&svg, "_a@L11:dot:", "_a", "No field of V4 needs dropping.");
}

fn option_exits(src: &str, early: usize, some: usize) {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "option_drop", src, false);
    resource(
        &svg,
        &format!("o@L{some}:dot:"),
        "When Rust matches Some, o",
    );
    enum_dot(
        &svg,
        &format!("o@L{early}:dot:"),
        "When Rust matches None, o",
        "None has no fields to drop.",
    );
}

#[test]
fn let_else_none_keeps_the_option() {
    let src = r#"fn f(o: Option<String>) {
    let Some(ref s) = o else { return };
    let n = s.len();
}
"#;
    // Reading the Option on this edge compiles. Its drop glue returns
    // immediately on tag zero, without visiting a String.
    probe(&src.replace("return", "let _ = &o; return"), None);
    option_exits(src, 2, 4);
}

#[test]
fn ordinary_match_none_keeps_the_option() {
    let src = r#"fn f(o: Option<String>) {
    match o {
        None => return,
        Some(ref s) => { let n = s.len(); }
    }
}
"#;
    probe(&src.replace("return", "{ let _ = &o; return }"), None);
    option_exits(src, 3, 6);
}

#[test]
fn let_else_discriminant_applies_to_its_own_binding() {
    // The written initializer constructs Some. Type-check each MIR
    // edge regardless. The separate String called value still drops.
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "p4_direct_holders");
    resource(
        &svg,
        "value@b20_p3@L97:dot:",
        "When Rust matches None, value",
    );
    resource(&svg, "pack@L102:dot:", "When Rust matches Some, pack");
    enum_dot(
        &svg,
        "pack@L97:dot:",
        "When Rust matches None, pack",
        "None has no fields to drop.",
    );
}

#[test]
fn two_early_returns_share_a_drop_but_not_a_discriminant() {
    // The tag values for Sleep and Ping feed different return
    // assignments and then the same drop(_1) in bb8.
    let src = r#"#[repr(i16)]
enum Task { Text(String) = 17, Sleep = -3, Ping(u8, bool) = 25 }
fn test(v: Task) {
    match v {
        Task::Sleep => return,
        Task::Ping(a, b) => { let _ = (a,b); return; }
        Task::Text(ref s) => { let k = s.len(); }
    }
}
"#;
    probe(src, None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "repr", src, false);
    enum_dot(
        &svg,
        "v@L5:dot:",
        "In the Sleep arm, v",
        "Sleep has no fields to drop.",
    );
    enum_dot(
        &svg,
        "v@L6:dot:",
        "In the Ping arm, v",
        "No field of Ping needs dropping.",
    );
    resource(&svg, "v@L9:dot:", "When Rust matches Text, v");
}

#[test]
fn the_drop_type_does_not_identify_an_inner_variant() {
    let src = r#"fn f(b: bool) {
    let a = Some(None::<String>);
    let t = if b { None } else { Some(String::from("go")) };
}
"#;
    probe(
        &src.replace("let t", "let _: &Option<Option<String>> = &a; let t"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "no_resource", src, false);
    for name in ["t", "a"] {
        on_dot(
            &svg,
            &format!("{name}@L4:dot:"),
            &format!("{name} goes out of scope. Its resource is dropped."),
            &format!("{name} goes out of scope. Resource dropped."),
            &["Its value", "Value dropped", "no fields to drop"],
        );
    }
}

#[test]
fn none_on_one_operand_does_not_describe_a_neighbor() {
    let src = r#"fn two_options(o: Option<String>) {
    let second = Some(String::from("second"));
    let Some(ref s) = o else { return };
    let n = s.len();
}
"#;
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "neighbor", src, false);
    resource(&svg, "second@L3:dot:", "When Rust matches None, second");
    enum_dot(
        &svg,
        "o@L3:dot:",
        "When Rust matches None, o",
        "None has no fields to drop.",
    );
}

#[test]
fn overwrites_and_mutable_borrows_can_replace_the_variant() {
    let src = r#"fn assigned_later(mut o: Option<String>) {
    let Some(ref s) = o else {
        o = Some(String::from("new"));
        return;
    };
    let n = s.len();
}
fn indirect(mut o: Option<String>) {
    fn change(v: &mut Option<String>) { *v = Some(String::from("changed")); }
    if let None = o {
        change(&mut o);
        return;
    }
}
"#;
    probe(
        &src.replace(
            "change(&mut o);",
            "change(&mut o); let _: &Option<String> = &o;",
        ),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "overwrite", src, false);
    // Locate by the precise exit rows, independent of any numbering
    // used for two different functions' parameters.
    for (line, full, brief) in [
        (4, "Its resource is dropped.", "Resource dropped."),
        (12, "Its resource is dropped.", "Resource dropped."),
    ] {
        let doc = Document::parse(&svg).unwrap();
        let dot = doc
            .descendants()
            .find_map(|n| {
                let id = n.attribute("data-rv-id")?;
                let text = n.attribute(replay::TEXT)?;
                (id.contains(&format!("@L{line}:dot:")) && text.contains("o goes out of scope."))
                    .then_some(id)
            })
            .unwrap();
        on_dot(
            &svg,
            dot,
            full,
            brief,
            &["None has no fields", "No field of"],
        );
    }
}

#[test]
fn fieldless_enum_can_run_its_own_destructor() {
    let src = r#"enum Actor { Exit, Work(String) }
impl Drop for Actor {
    fn drop(&mut self) { let _ = self; }
}
fn cleanup() {
    let x = Actor::Exit;
}
"#;
    probe(src, None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "actor", src, false);
    custom_dot(&svg, "x@L7:dot:", "x", "Rust runs its Drop implementation.");
}

#[test]
fn copy_fields_and_the_wildcard_covering_different_payloads() {
    let src = r#"enum Job { Rest, Tick(u32), Run(String) }
fn fallback(t: Job) {
    match t {
        Job::Tick(n) => { let _ = n; },
        _ => return,
    }
}
"#;
    probe(
        &src.replace("let _ = n", "let _: u32 = n; let _ = &t"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "copy_fields", src, false);
    enum_dot(
        &svg,
        "t@L7:dot:",
        "When Rust matches Tick, t",
        "No field of Tick needs dropping.",
    );
    on_dot(
        &svg,
        "t@L5:dot:",
        "t goes out of scope. Its resource is dropped.",
        "t goes out of scope. Resource dropped.",
        &["Its value", "Value dropped", "has no fields", "No field of"],
    );
}

#[test]
fn method_boolean_is_not_a_direct_discriminant() {
    let src = include_str!("../../../scripts/attachment-tests/routes/r2_test.rs");
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "is_none", src, false);
    on_dot(
        &svg,
        "o@L3:dot:",
        "When o.is_none() is true, o goes out of scope. Its resource is dropped.",
        "When o.is_none() is true, o goes out of scope. Resource dropped.",
        &["Its value", "Value dropped", "has no fields"],
    );
}

#[test]
fn definite_drop_on_return_only_proves_the_option() {
    let src = r#"fn join_boxes(a: Option<Box<String>>, b: Option<Box<String>>) -> Option<String> {
    let left = a?;
    let right = b?;
    Some(format!("{left}-{right}"))
}
"#;
    // When a? exits, b is still initialized but may be None.
    probe(&src.replace("let left", "let _ = &b; let left"), None);
    probe(
        &src.replace("Some(format!", "let _ = &b; Some(format!"),
        Some("E0382"),
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(d.path(), "option_return", src, false);
    on_dot(
        &svg,
        "b@L2:dot:",
        "When ? takes the early exit, b’s resource is dropped when the function returns.",
        "When ? takes the early exit, b dropped on return.",
        &["value is dropped", "Value dropped", "has no fields"],
    );
    let b = side["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["fact"]["kind"] == "Drop"
                && p["fact"]["place"]["name"] == "b"
                && p["definite_drop"] == true
        })
        .unwrap();
    assert_eq!(b["fact"]["flag"], true);
    // The residual return writes _0 in bb5. After dropping the
    // ControlFlow temporary in bb6, bb28 drops the intact argument.
    assert_eq!(b["fact"]["exit"], json!([5, 4]));
    assert_eq!(
        b["drop_suffix"],
        json!(["bb5[4]", "bb6[0]", "bb6[1]", "bb6[2]", "bb27[0]", "bb27[1]", "bb28[0]", "bb28[1]"])
    );
}

#[test]
fn common_drop_on_both_paths_keeps_the_inner_variant_open() {
    let src = r#"fn pair(a: (Option<Option<String>>, Option<Option<String>>), b: Option<String>) -> usize {
    if let (Some(x), None) | (None, Some(x)) = a && let Some(y) = b {
        x.as_ref().map_or(0, String::len) + y.len()
    } else {
        b.map_or(0, |s| s.len())
    }
}
"#;
    probe(
        &src.replace("x.as_ref()", "let _: &Option<String> = &x; x.as_ref()"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "two_paths", src, false);
    on_dot(
        &svg,
        "x@L4:dot:",
        "x goes out of scope on both paths. Its resource is dropped.",
        "x goes out of scope on both paths. Resource dropped.",
        &["Its value", "Value dropped", "has no fields"],
    );
}

#[test]
fn optional_field_needs_drop_without_proving_a_payload() {
    let src = r#"struct Buffer(Option<String>);
fn f() {
    let data = Buffer(None);
    let tab = (None::<String>, 0_i32);
}
"#;
    probe(
        &src.replace("let tab", "let None = data.0 else { return }; let tab"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "optional_field", src, false);
    for name in ["data", "tab"] {
        on_dot(
            &svg,
            &format!("{name}@L5:dot:"),
            &format!("{name} goes out of scope. Its resource is dropped."),
            &format!("{name} goes out of scope. Resource dropped."),
            &["Its value", "Value dropped", "has no fields"],
        );
    }
}

// One arrival has a real drop and another has no binding to drop.
// Do not suppress the StorageDead just because a destructor reaches it.
fn check_shared_end(svg: &str, mark: &str, name: &str, at: usize, later: &str) {
    if let Some(line) = later.strip_prefix('L').and_then(|s| s.parse::<usize>().ok()) {
        let expected = format!("When L{at}’s ? takes the early exit, {name} isn’t in scope yet. When L{line}’s ? takes the early exit, {name} goes out of scope.");
        return on_dot(svg, mark, &expected, &expected, &["the scope for", "end of scope for", "hasn’t bound"]);
    }
    let before = format!("When ? returns early on L{at}, Rust hasn’t bound {name} yet.");
    let after = format!("When ? returns early on {later}, {name}");
    on_dot(
        svg,
        mark,
        &format!("{before} {after} goes out of scope."),
        &format!("{before} {after} leaves scope."),
        &["the scope for", "end of scope for"],
    );
}

#[test]
fn shared_end_with_only_one_destructor_arrival() {
    let src = r#"fn join_boxes(a: Option<Box<String>>, b: Option<Box<String>>) -> Option<String> {
    let left = a?;
    let right = b?;
    Some(format!("{left}-{right}"))
}
"#;
    probe(&src.replace("a?", "{ let _ = &left; a }?"), Some("E0425"));
    probe(&src.replace("b?", "{ let _ = &left; b }?"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "partial_drop", src, false);
    check_shared_end(&svg, "left@L5:dot:", "left", 2, "L3");
    resource(&svg, "left@L5:dot:", "After two ? operations succeed, left");
    resource(
        &svg,
        "left@L3:dot:",
        "When one ? succeeds and the next fails, left",
    );
}

#[test]
fn shared_end_keeps_two_different_drop_arrivals() {
    let src = include_str!("../../../rustviz-plugin/tests/try_after_fnonce_call_1136.rs");
    let from = "let u = g()?;";
    assert_eq!(src.matches(from).count(), 1);
    probe(
        &src.replace(from, "let u = { let _ = &u; g() }?;"),
        Some("E0425"),
    );
    probe(&src.replace(from, "let u = g()?; let _ = &u;"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "try_after_fnonce_call_1136");
    check_shared_end(&svg, "u@L32:dot:", "u", 28, "L29 or L30");
    resource(
        &svg,
        "u@L29:dot:",
        "When one ? succeeds and the next fails, u",
    );
    resource(
        &svg,
        "u@L30:dot:",
        "When two ? operations succeed and the next fails, u",
    );
}

#[test]
fn shared_end_preserves_the_first_declaration_under_a_shadow() {
    let src = include_str!(
        "../../../rustviz-plugin/tests/edition2024/rv3_1907_shared_row_reservation.rs"
    );
    // The second s4 is a reference. Keep an explicit borrow of the
    // first binding across the shadow for the later read.
    let early = src.replace("let s4 = o?;", "let s4 = { let _ = &s4; o }?;");
    let later = src
        .replace("let s4 = &s4;", "let held: &String = &s4; let s4 = &s4;")
        .replace(
            "let n = len_opt(&s3)?;",
            "let _: &String = held; let n = len_opt(&s3)?;",
        );
    assert!(later.contains("let _: &String = held;"));
    probe(&early, Some("E0425"));
    probe(&later, None);
    let d = tempfile::tempdir().unwrap();
    let (svg, records) = render(d.path(), "edition2024/rv3_1907_shared_row_reservation");
    check_shared_end(&svg, "s4@L39:dot:", "s4", 18, "L36");
    let ends: Vec<_> = records
        .iter()
        .filter(|p| {
            p["mark"]
                .as_str()
                .is_some_and(|s| s.starts_with("s4@L39:dot:"))
                && p["fact"]["kind"] == "StorageEnd"
                && p["explain"].as_str().unwrap().contains("s4 isn’t in scope yet")
        })
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0]["fact"]["place"]["id"]["local"], 19);
    assert_eq!(ends[0]["witness"], "Point(At(bb78[0]))");
    resource(&svg, "s4@L36:dot:", "When len_opt(&amp;s3)? fails, s4");
}

#[test]
fn shared_end_in_a_nested_block() {
    let src = r#"fn both(o: Option<String>, n: Option<usize>, run: bool) -> Option<usize> {
    if run {
        let entry = o?;
        let count = n?;
        let _ = entry.len() + count;
    }
    Some(0)
}
"#;
    probe(&src.replace("o?", "{ let _ = &entry; o }?"), Some("E0425"));
    probe(&src.replace("n?", "{ let _ = &entry; n }?"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "inside_if", src, false);
    check_shared_end(&svg, "entry@L6:dot:", "entry", 3, "L4");
    resource(&svg, "entry@L6:dot:", "When n? succeeds, entry");
    resource(&svg, "entry@L4:dot:", "When n? fails, entry");
}

#[test]
fn shared_end_with_later_explicit_return() {
    let src = r#"fn read_value(o: Option<String>, stop: bool) -> Option<usize> {
    let token = o?;
    if stop {
        return Some(token.len());
    }
    Some(0)
}
"#;
    probe(&src.replace("o?", "{ let _ = &token; o }?"), Some("E0425"));
    probe(&src.replace("return", "let _ = &token; return"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "explicit_late", src, false);
    let s = "When ? returns early on L2, Rust hasn’t bound token yet. On return at L4, token";
    on_dot(
        &svg,
        "token@L7:dot:",
        &format!("{s} goes out of scope."),
        &format!("{s} leaves scope."),
        &["the scope for", "end of scope for"],
    );
    resource(
        &svg,
        "token@L7:dot:",
        "When ? succeeds and stop is false, token",
    );
    resource(&svg, "token@L4:dot:", "token");
}

// The 25-word budget applies to an entire record. Spell out the
// distinction by binding stage when the individual lines do not fit.
const MANY: &str = r#"fn many(a: Option<usize>, b: Option<()>) -> Option<usize> {
    let value = a?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    b?;
    Some(value)
}
"#;

fn check_long_chain(src: &str, mark: &str, words: &str, count: usize) {
    probe(&src.replace("a?", "{ let _ = &value; a }?"), Some("E0425"));
    probe(&src.replace("b?", "{ let _ = &value; b }?"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, records) = render_source(d.path(), "many", src, false);
    on_dot(
        &svg,
        mark,
        words,
        words,
        &["the scope for", "end of scope for"],
    );
    let changed: Vec<_> = records["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["explain"] == words)
        .collect();
    assert_eq!(changed.len(), 1);
    let arrivals = changed[0]["early_exits"].as_array().unwrap();
    assert_eq!(arrivals.len(), count);
    let lines: Vec<_> = arrivals.iter().map(|s| s[0].as_u64().unwrap()).collect();
    let mut expected: Vec<_> = (2..=10).collect();
    if count == 10 {
        expected.push(12);
    }
    assert_eq!(lines, expected);
    assert_eq!(arrivals.iter().filter(|s| s[1] == true).count(), 9);
}

#[test]
fn long_chain_still_distinguishes_binding_stages() {
    check_long_chain(MANY, "value@L12:dot:",
        "Rust skips binding value if ? returns early during value’s initializer. Once bound, value leaves scope when ? returns early.",
        9);
}

#[test]
fn long_chain_including_a_written_return() {
    let src = MANY
        .replace("b: Option<()>", "b: Option<()>, stop: bool")
        .replace(
            "    Some(value)",
            "    if stop {\n        return Some(value);\n    }\n    Some(value)",
        );
    check_long_chain(&src, "value@L15:dot:",
        "Rust skips binding value if a return interrupts value’s initializer. Once bound, value leaves scope on return.",
        10);
}

// On these tails all returns leave while the initializer is being
// evaluated. The successful fallthrough has its own normal end.
fn interrupted_at(svg: &str, mark: &str, when: &str, name: &str) {
    let tail = format!("without initializing {name}. Rust skips binding {name}.");
    on_dot(
        svg,
        mark,
        &format!("{when}, execution leaves this scope {tail}"),
        &format!("{when}, scope ends {tail}"),
        &[],
    );
}

#[test]
fn checked_arm_that_does_not_bind_the_result() {
    let src = include_str!("../../../rustviz-plugin/tests/arm_value_after_early_exit_1501.rs");
    assert_eq!(src.matches("o?;").count(), 1);
    probe(&src.replace("o?;", "let _ = &t4; o?;"), Some("E0425"));
    probe(
        &src.replace("Some(t4.len())", "let _ = &t4; Some(t4.len())"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "arm_value_after_early_exit_1501");
    interrupted_at(&svg, "t4@L51:dot:", "When ? returns early on L45", "t4");
    resource(&svg, "t4@L51:dot:", "t4");
}

#[test]
fn mixed_return_kinds_both_before_binding() {
    let src =
        include_str!("../../../rustviz-plugin/tests/rtfix1_rt34_try_result_reborrow_param.rs");
    for old in ["let count = check?;", "return Ok(fallback);"] {
        probe(
            &src.replace(old, &format!("let _ = &n; {old}")),
            Some("E0425"),
        );
    }
    probe(&src.replace("if n <", "let _ = &n; if n <"), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "rtfix1_rt34_try_result_reborrow_param");
    interrupted_at(&svg, "n@L13:dot:", "On early return at L8 or L10", "n");
}

#[test]
fn nested_match_returns_both_before_binding() {
    let src = r#"fn tag_band(major: u8, minor: u8, s: String) -> String {
    let prefix = match major {
        1..=3 => match minor {
            0..=9 => "v1",
            _ => return String::from("bad-minor"),
        },
        _ => return String::from("bad-major"),
    };
    format!("{prefix}:{s}")
}
"#;
    for e in ["bad-minor", "bad-major"] {
        let stmt = format!("return String::from(\"{e}\")");
        probe(
            &src.replace(&stmt, &format!("{{ let _ = &prefix; {stmt} }}")),
            Some("E0425"),
        );
    }
    probe(&src.replace("format!(", "let _ = &prefix; format!("), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "nested", src, false);
    interrupted_at(
        &svg,
        "prefix@L10:dot:",
        "On the return at L5 or L7",
        "prefix",
    );
}

#[test]
fn returning_from_a_staged_tuple_does_not_bind_it() {
    let src = include_str!("../../../rustviz-plugin/tests/staged_residual_drop_1911.rs");
    let start = "s = String::from(\"replacement\");\n        tail?";
    assert_eq!(src.matches(start).count(), 1);
    probe(
        &src.replace(start, &format!("let _ = &value; {start}")),
        Some("E0425"),
    );
    probe(
        &src.replace("drop((value, s));", "let _ = &value; drop((value, s));"),
        None,
    );
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render(d.path(), "staged_residual_drop_1911");
    for (name, line) in [("b14_p7", 48), ("b15_p8", 57), ("b16_p9", 66)] {
        interrupted_at(
            &svg,
            &format!("value@{name}@L{}:dot:", line + 4),
            &format!("When ? returns early on L{line}"),
            "value",
        );
    }
}

#[test]
fn a_bare_declaration_is_in_scope_even_when_uninitialized() {
    let initialized = r#"fn later(check: Option<usize>) -> Option<usize> {
    let token = {
        let count = check?;
        if count == 0 {
            return None;
        }
        count
    };
    Some(token)
}
"#;
    let bare = initialized.replace("let token = {", "let token: usize;\n    token = {");
    for operation in ["let count = check?;", "return None;"] {
        let read = format!("let _ = &token; {operation}");
        probe(&bare.replace(operation, &read), Some("E0381"));
        probe(&initialized.replace(operation, &read), Some("E0425"));
    }
    for src in [bare.as_str(), initialized] {
        probe(
            &src.replace("Some(token)", "let _ = &token; Some(token)"),
            None,
        );
    }
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "bare", &bare, false);
    on_dot(
        &svg,
        "token@L11:dot:",
        "On early return at L4 or L6, execution leaves this scope without initializing token.",
        "On early return at L4 or L6, scope ends without initializing token.",
        &["skips binding token", "hasn’t bound token"],
    );
    let (other, _) = render_source(d.path(), "decl_init", initialized, false);
    interrupted_at(
        &other,
        "token@L8:dot:",
        "On early return at L3 or L5",
        "token",
    );
}

// The first residual can end a still-initialized value that is
// consumed later on this very line. A bare "?" does not identify it.
fn checked_operand(
    src: &str,
    statement: &str,
    first: &str,
    second: &str,
    held: &str,
    mark: &str,
    noun: &str,
) {
    assert_eq!(src.matches(statement).count(), 1);
    let before = statement.replace(first, &format!("{{ let _ = &{held}; {first} }}"));
    let after = statement.replace(
        second,
        &format!("{{ let payload = {second}; let _ = &{held}; payload }}"),
    );
    probe(&src.replace(statement, &before), None);
    probe(&src.replace(statement, &after), Some("E0382"));
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "operands", src, false);
    let full = format!("When {first} fails, {held}’s {noun} is dropped when the function returns.");
    let brief = format!("When {first} fails, {held} dropped on return.");
    let wrong_full = full.replace(first, second);
    let wrong_brief = brief.replace(first, second);
    on_dot(&svg, mark, &full, &brief, &[&wrong_full, &wrong_brief]);
}

#[test]
fn exit_before_destructuring_assignment_keeps_the_unevaluated_operand() {
    let src = r#"struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn replace_both(mut a: Guard, mut b: Guard, oa: Option<Guard>, ob: Option<Guard>) -> Option<(Guard, Guard)> {
    (a, b) = (oa?, ob?);
    Some((a, b))
}
"#;
    checked_operand(
        src,
        "(a, b) = (oa?, ob?);",
        "oa?",
        "ob?",
        "ob",
        "ob@L7:dot:",
        "resource",
    );
}

#[test]
fn exit_before_overwrite_still_drops_the_replacement() {
    checked_operand(
        include_str!("../../../rustviz-plugin/tests/drop_exit_sites_1904.rs"),
        "first?; s = replacement; second?;",
        "first?",
        "second?",
        "replacement",
        "replacement@b14_p4@L76:dot:",
        "resource",
    );
}

#[test]
fn exit_before_conditional_move_has_the_whole_local() {
    checked_operand(
        include_str!("../../../rustviz-plugin/tests/p4_join_review.rs"),
        "a?; if c { drop(local); } b?;",
        "a?",
        "b?",
        "local",
        "local@b16_p0@L103:dot:",
        "resource",
    );
}

#[test]
fn first_exit_before_constructing_the_pair() {
    checked_operand(
        include_str!("../../../rustviz-plugin/tests/rv3_review_value_results.rs"),
        "Ok(Out::Pair(a?, b?))",
        "a?",
        "b?",
        "b",
        "b@L38:dot:",
        "resource",
    );
}

#[test]
fn first_error_drops_the_right_operand() {
    checked_operand(
        include_str!("../../../rustviz-plugin/tests/try_two_operands_on_a_line.rs"),
        "let n = a? + b?;\n    Ok(n)",
        "a?",
        "b?",
        "b",
        "b@L6:dot:",
        "resource",
    );
}

// Require the actual StorageDead as well as the empty-payload
// evidence. A check on a variant alone cannot end a binding.
fn empty_then_end(file: &str, mark: &str, name: &str, tag: &str, at: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, records) = render(dir.path(), file);
    on_dot(
        &svg,
        mark,
        &format!("The {tag} variant of {name} has nothing left to drop."),
        &format!("Nothing to drop in {name}’s {tag} variant."),
        &[],
    );
    on_dot(
        &svg,
        mark,
        &format!("{name} goes out of scope."),
        &format!("{name} leaves scope."),
        &[],
    );
    let ends: Vec<_> = records
        .iter()
        .filter(|q| {
            q["mark"] == mark
                && q["fact"]["kind"] == "StorageEnd"
                && q["fact"]["initialized"] == true
        })
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0]["witness"], format!("Point(At({at}))"));
    let slot = &ends[0]["fact"]["place"]["id"];
    assert!(records.iter().any(|q| q["mark"] == mark
        && q["fact"]["kind"] == "NoPayload"
        && q["fact"]["known"] == tag
        && &q["fact"]["subject"] == slot));
}

#[test]
fn entry_ends_after_the_some_payload_is_gone() {
    empty_then_end(
        "iflet_tuple_pattern",
        "entry@L20:dot:owner_go_out_of_scope",
        "entry",
        "Some",
        "bb51[0]",
    );
}
#[test]
fn none_still_has_a_lexical_end() {
    empty_then_end(
        "mut_ref_moved_in_arm_1416",
        "o@b10_p1@L72:dot:owner_go_out_of_scope",
        "o",
        "None",
        "bb13[0]",
    );
}
#[test]
fn reused_name_keeps_the_right_ok_end() {
    empty_then_end(
        "ref_binding_name_reused",
        "r@L11:dot:owner_go_out_of_scope",
        "r",
        "Ok",
        "bb17[0]",
    );
}
#[test]
fn end_after_both_pair_fields_leave() {
    empty_then_end(
        "rv3_value_origins",
        "pair@b17_p1@L41:dot:owner_go_out_of_scope",
        "pair",
        "Pair",
        "bb53[0]",
    );
}
#[test]
fn end_after_the_message_body_leaves() {
    empty_then_end(
        "rv3_value_origins",
        "message@L41:dot:owner_go_out_of_scope",
        "message",
        "Write",
        "bb58[0]",
    );
}

// The discriminant read is through a fresh shared borrow of the
// local itself. A reference selected between owners is insufficient.
#[test]
fn fields_after_matching_a_borrow_of_the_owner() {
    let src = r#"fn held(o: Option<String>) -> usize {
    let Some(s) = &o else { return 0; };
    s.len()
}
"#;
    probe(&src.replace("return 0", "let _ = &o; return 0"), None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "shared_tag", src, false);
    enum_dot(
        &svg,
        "o@L2:dot:exit_path_drop",
        "o",
        "None has no fields to drop.",
    );
    resource(&svg, "o@L4:dot:", "When Rust matches Some, o");

    let selected = r#"fn held(o: Option<String>, p: Option<String>, which: bool) -> usize {
    let chosen = if which { &o } else { &p };
    let Some(s) = chosen else { return 0; };
    s.len()
}
"#;
    let (svg, _) = render_source(dir.path(), "chosen_ref", selected, false);
    for name in ["o", "p"] {
        on_dot(
            &svg,
            &format!("{name}@L3:dot:exit_path_drop"),
            &format!("{name} goes out of scope. Its resource is dropped."),
            &format!("{name} goes out of scope. Resource dropped."),
            &["has no fields", "Its value", "Value dropped"],
        );
    }
}

#[test]
fn discriminant_through_a_borrow_with_a_user_enum() {
    let src = r#"pub enum Packet { End, Bytes(Vec<u8>) }
pub fn held(p: Packet) -> usize {
    let Packet::Bytes(s) = &p else { return 0; };
    s.len()
}
"#;
    probe(&src.replace("return 0", "let _ = &p; return 0"), None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "shared_unit", src, false);
    enum_dot(
        &svg,
        "p@L3:dot:exit_path_drop",
        "p",
        "End has no fields to drop.",
    );
    resource(&svg, "p@L5:dot:", "When Rust matches Bytes, p");
}

#[test]
fn new_value_supersedes_a_test_through_a_shared_borrow() {
    let src = r#"fn held(o: Option<String>) -> usize {
    let None = &o else { return o.as_ref().unwrap().len(); };
    0
}
"#;
    probe(
        &src.replace("else { return", "else { let _ = &o; return"),
        None,
    );
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "reverse_tag", src, false);
    enum_dot(
        &svg,
        "o@L4:dot:",
        "When Rust matches None, o",
        "None has no fields to drop.",
    );

    let changed = r#"fn held(mut o: Option<String>) -> usize {
    let Some(s) = &o else {
        o = Some(String::new());
        return o.as_ref().unwrap().len();
    };
    s.len()
}
"#;
    let (svg, _) = render_source(dir.path(), "changed_tag", changed, false);
    resource(&svg, "o@L4:dot:static_lend+", "o");
}

#[test]
fn definite_return_keeps_the_custom_drop_for_a_fieldless_enum() {
    // Arm 0 writes Trace::Early to _0. The drop of spare runs
    // before the caller resumes. Arm 1 instead moves spare to _0.
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "scope_drop_edges");
    on_dot(&svg,"spare@L12:dot:",
        "In the 0 arm, spare’s resource is dropped when the function returns. Rust runs its Drop implementation.",
        "In the 0 arm, spare dropped on return. Rust runs its Drop implementation.",
        &["field","value is dropped","Value dropped","Rust skips"]);
    custom_dot(
        &svg,
        "spare@L18:dot:",
        "When the _ arm runs, spare",
        "Rust runs its Drop implementation.",
    );
}

// This name can be assigned on the return path. Reading it before
// assignment is E0381, distinct from E0425 inside an initializer.
fn declared_return(
    src: &str,
    name: &str,
    statement: &str,
    init: &str,
    mark: &str,
    path: &str,
    line: usize,
) {
    assert_eq!(src.matches(statement).count(), 1);
    let read = format!("let _ = &{name}; {statement}");
    let assigned = format!("{name} = {init}; {read}");
    probe(
        &src.replace(statement, &format!("{{ {read} }}")),
        Some("E0381"),
    );
    probe(&src.replace(statement, &format!("{{ {assigned} }}")), None);
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "declared_return", src, false);
    let suffix =
        format!("at L{line} without initializing {name}. {name} was in scope but unreadable.");
    on_dot(
        &svg,
        mark,
        &format!("{path}, execution returns {suffix}"),
        &format!("{path}, return {suffix}"),
        &["skips binding", "hasn’t bound"],
    );
}

#[test]
fn a_return_can_leave_a_declared_string_uninitialized() {
    declared_return(
        include_str!("../../../rustviz-plugin/tests/join_type_wording.rs"),
        "s",
        "return;",
        "String::new()",
        "s@b4_p1@L18:dot:",
        "When flag is true",
        13,
    );
}

#[test]
fn unassigned_value_on_the_inner_return() {
    declared_return(
        include_str!("../../../rustviz-plugin/tests/rv3_1935_return_before_join.rs"),
        "out",
        "return;",
        r#"Log("assigned")"#,
        "out@L30:dot:",
        "When the Boolean constant tests true and early is true",
        25,
    );
}

#[test]
fn bare_let_before_an_enum_match() {
    let src = r#"enum Auth {
    Token(String),
    Guest,
    Banned,
}

fn session_user(auth: Auth) -> Option<String> {
    let user;
    match auth {
        Auth::Token(tok) => user = tok,
        Auth::Guest => user = String::from("anon"),
        Auth::Banned => return None,
    }
    Some(user)
}
"#;
    declared_return(
        src,
        "user",
        "return None",
        "String::new()",
        "user@L15:dot:",
        "When Rust matches Banned",
        12,
    );
}

#[test]
fn unassigned_name_at_a_nested_match_return() {
    let src = r#"fn decode(a: Option<u8>, b: Option<String>) -> String {
    let out;
    match a {
        Some(1) => match b {
            Some(s) => out = s,
            None => return String::from("missing"),
        },
        Some(_) => out = String::from("other"),
        None => panic!("no code"),
    }
    out
}
"#;
    declared_return(
        src,
        "out",
        r#"return String::from("missing")"#,
        "String::new()",
        "out@L12:dot:",
        "When the None arm runs",
        6,
    );
}

// The first successful branch drops the old s, if initialized, before
// replacement. Only its failure can leave the old conditional s on
// the return suffix. A later failure always drops the replacement.
fn conditional_replacement(first: &str, second: &str) {
    let src = include_str!("../../../rustviz-plugin/tests/drop_exit_sites_1904.rs");
    let line = "first?; s = replacement; second?;";
    let statement = format!("{first}; s = replacement; {second};");
    let before = format!("{first}; let _ = &s; s = replacement; {second};");
    let after = format!("{first}; s = replacement; let _ = &s; {second};");
    probe(&src.replace(line, &before), Some("E0381"));
    probe(&src.replace(line, &after), None);
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "replace", &src.replace(line, &statement), false);
    let mark = "s@b14_p1@L76:dot:acquire+owner_drop_at_reassign+exit_path_drop";
    for outcome in ["succeeds", "fails"] {
        let head = format!("When {first} {outcome}, ");
        let wrong = format!("When {second} {outcome}, ");
        on_dot(
            &svg,
            mark,
            &format!("{head}Rust checks a drop flag and drops s only if it still holds a value."),
            &format!("{head}s dropped if initialized."),
            &[
                &format!("{wrong}Rust checks a drop flag"),
                &format!("{wrong}s dropped if initialized."),
                "When ? succeeds, Rust checks a drop flag",
                "When ? takes the early exit, Rust checks a drop flag",
                "When ? succeeds, s dropped if initialized.",
                "When ? takes the early exit, s dropped if initialized.",
            ],
        );
    }
    on_dot(
        &svg,
        mark,
        "When one ? succeeds and the next fails, s’s resource is dropped when the function returns.",
        "When one ? succeeds and the next fails, s dropped on return.",
        &[],
    );
}

#[test]
fn conditional_drop_names_the_operand_before_replacement() {
    conditional_replacement("first?", "second?");
}

#[test]
fn swapped_operands_follow_the_real_question_arm() {
    conditional_replacement("second?", "first?");
}

#[test]
fn repeated_question_spelling_cannot_label_the_first_arm() {
    // Both calls read the same Copy input. Its spelling cannot identify
    // either call even though their MIR locations are different.
    let src = include_str!("../../../rustviz-plugin/tests/drop_exit_sites_1904.rs")
        .replace("second?;", "first?;");
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "repeated", &src, false);
    on_dot(
        &svg,
        "s@b14_p1@L76:dot:acquire+owner_drop_at_reassign+exit_path_drop",
        "When ? succeeds, Rust checks a drop flag",
        "When ? succeeds, s dropped if initialized.",
        &["When first? succeeds,", "When first? fails,"],
    );
    // A call that borrows the same input has a different HIR
    // spelling. It can identify the first branch without ambiguity.
    conditional_replacement("first.as_ref()?", "first?");
}

// A residual and the two outcomes of a test in the success branch
// end one binding in three mutually exclusive places.
mod after_question {
    use super::*;

    fn outcomes(
        svg: &str,
        records: &[Value],
        name: &str,
        line: usize,
        exit: usize,
        variant: Option<&str>,
    ) {
        let doc = Document::parse(svg).unwrap();
        let target = |row| {
            let id = format!("{name}@L{row}:dot:");
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-id")
                        .is_some_and(|m| m.starts_with(&id) && m.contains("go_out_of_scope"))
                })
                .unwrap_or_else(|| panic!("missing {id}"))
        };
        let dot = target(line);
        let success = format!("When ? succeeds, {name} goes out of scope on both paths.");
        for (attr, end, drop) in [
            (
                replay::TEXT,
                "goes out of scope",
                "Its resource is dropped.",
            ),
            (replay::BRIEF, "leaves scope", "Resource dropped."),
        ] {
            let expected = if let Some(tag) = variant {
                let early =
                    format!("When matching {tag} and ? fails, {name} goes out of scope. {drop}");
                assert_eq!(target(exit).attribute(attr), Some(early.as_str()));
                format!("{success} {drop}")
            } else {
                let early = format!("When matching Some and ? fails, {name} {end}.");
                assert_eq!(target(exit).attribute(attr), Some(early.as_str()));
                success.clone()
            };
            assert_eq!(
                dot.attribute(attr),
                Some(expected.as_str()),
                "{name} L{line}"
            );
        }

        let mark = dot.attribute("data-rv-id").unwrap();
        let i = records
            .iter()
            .position(|r| r["mark"] == mark && r["phrase"]["ScopeAfterQuestion"].is_object())
            .unwrap();
        let first = &records[i];
        let path = &first["phrase"]["ScopeAfterQuestion"];
        let j = records
            .iter()
            .position(|r| r["mark"] == mark && r["phrase"] == "EitherOutcome")
            .unwrap();
        let last = &records[j];
        let k = records
            .iter()
            .position(|r| {
                r["body"] == first["body"]
                    && r["fact"]["place"] == first["fact"]["place"]
                    && r["early_exits"][0][2] == path["write"]
            })
            .unwrap();
        let residual = &records[k];
        let earlier = target(exit);
        assert_eq!(residual["mark"], earlier.attribute("data-rv-id").unwrap());
        assert_ne!(residual["node"], first["node"]);
        assert_eq!(residual["column_hash"], first["column_hash"]);
        assert_eq!(residual["early_exits"][0][0], exit);
        assert_eq!(residual["early_exits"][0][1], true);
        assert_eq!(
            residual["fact"]["kind"],
            if variant.is_some() {
                "Drop"
            } else {
                "StorageEnd"
            }
        );
        assert_eq!(residual["fact"]["place"], last["fact"]["place"]);
        assert_ne!(first["arm"], last["arm"]);
        assert_ne!(first["witness"], last["witness"]);
        assert_ne!(first["witness"], residual["witness"]);
        assert_eq!(replay::audit(&doc, svg, records, records), Ok(()));
        if variant.is_none() {
            assert_eq!(residual["on_exit_row"], true);
            let token = format!(
                "ScopeEnd@{}^{}/_{}",
                path["failure"].as_str().unwrap(),
                path["write"].as_str().unwrap(),
                first["fact"]["place"]["id"]["local"],
            );
            assert_eq!(
                earlier.attribute("data-rv-effect").unwrap().split_whitespace()
                    .filter(|&x| x == token).count(),
                1,
            );
            // Change both copies together. The audit must read the exit,
            // scope end and storage identity from the visible dot itself.
            for wrong in [
                token.replace(path["write"].as_str().unwrap(), "bb999[0]"),
                token.replace(path["failure"].as_str().unwrap(), "bb999[0]"),
                format!("{}/_0", token.split_once('/').unwrap().0),
            ] {
                let changed = svg.replace(&token, &wrong);
                let bad = Document::parse(&changed).unwrap();
                assert_eq!(
                    replay::audit(&bad, &changed, records, records),
                    Err("wrong scope end on question mark"),
                    "{wrong}"
                );
            }
            for (field, bad) in [
                ("/early_exits/0/0", json!(line)),
                ("/question_end/at/0", json!(999)),
                ("/question_end/exit/0", json!(999)),
                ("/on_exit_row", json!(false)),
                ("/column_hash", json!(0)),
                ("/delivery", json!("bb999[0]")),
            ] {
                let mut altered = records.to_vec();
                *altered[k].pointer_mut(field).unwrap() = bad;
                assert_eq!(
                    replay::audit(&doc, svg, &altered, &altered),
                    Err("wrong scope end on question mark"),
                    "{field}"
                );
            }
            let mut parameter = records.to_vec();
            parameter[k]["fact"]["parameter"] = json!(true);
            // The joint success proof precedes the exit in document order.
            assert_eq!(
                replay::audit(&doc, svg, &parameter, &parameter),
                Err("unmatched residual at scope end")
            );
            // A real local omits this field. The terminal check also
            // rejects a stray field that the success proof cannot see.
            parameter[k]["fact"]["parameter"] = json!(false);
            assert_eq!(
                replay::audit(&doc, svg, &parameter, &parameter),
                Err("wrong scope end on question mark")
            );
        }
        // Changing the accepted and submitted copies identically still has
        // to fail. Merely retaining two unrelated ends is not enough.
        for (idx, field, bad) in [
            (i, "/phrase", json!("EitherScope")),
            (i, "/phrase/ScopeAfterQuestion/write", json!("bb999[0]")),
            (i, "/phrase/ScopeAfterQuestion/failure", json!("bb999[0]")),
            (k, "/early_exits/0/1", json!(false)),
            (k, "/cue", Value::Null),
            (k, "/arm", first["arm"].clone()),
            (k, "/fact/place/id/local", json!(0)),
            (j, "/arm", first["arm"].clone()),
            (j, "/witness", first["witness"].clone()),
            (
                j,
                if variant.is_some() {
                    "/fact/flag"
                } else {
                    "/fact/initialized"
                },
                json!(variant.is_some()),
            ),
        ] {
            let mut altered = records.to_vec();
            *altered[idx].pointer_mut(field).unwrap() = bad;
            assert!(
                replay::audit(&doc, svg, &altered, &altered).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn owner_checked_through_a_call() {
        // _5 receives the String in bb3. bb6 selects a residual (bb11
        // drop) or bb9. Its two successors force bb13 and bb17 drops.
        let d = tempfile::tempdir().unwrap();
        let (svg, r) = render(d.path(), "edition2024/if_let_chain_else_try_moved");
        outcomes(&svg, &r, "a", 14, 12, Some("Some"));
    }

    #[test]
    fn reference_checked_through_a_call() {
        // The same shape with &x binds _6. StorageDead in bb11, bb13
        // and bb17 is not destruction of the String borrowed through a.
        let d = tempfile::tempdir().unwrap();
        let (svg, r) = render(d.path(), "edition2024/if_let_chain_else_try");
        outcomes(&svg, &r, "a", 17, 15, None);
    }

    fn check_source(src: &str, name: &str, line: usize, exit: usize, tag: Option<&str>) {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(d.path(), name, src, true);
        outcomes(
            &svg,
            log["records"].as_array().unwrap(),
            "s",
            line,
            exit,
            tag,
        );
    }

    #[test]
    fn comparison_on_the_continuation() {
        // bb3 selects bb5 -> bb7 -> bb8 (return) or bb6 -> bb9.
        // bb9's two targets drop _4 at bb12 and bb11 respectively.
        check_source(
            r#"// combo: let_chain + try_op: using ? inside the second leg of an if-let chain drops the binding moved in the first leg on early return
fn parse_both(a: Option<String>, b: Option<&str>) -> Option<usize> {
    if let Some(s) = a && b?.len() > 0 {
        Some(s.len())
    } else {
        None
    }
}

fn main() {
    let _ = parse_both(Some(String::from("hi")), None);
}
"#,
            "compare",
            5,
            3,
            Some("Some"),
        );
    }

    #[test]
    fn ok_payload_on_the_continuation() {
        check_source(
            r#"fn test(a: Result<String, ()>, b: Result<bool, ()>) -> Result<usize, ()> {
    if let Ok(s) = a && b? {
        Ok(s.len())
    } else {
        Err(())
    }
}
"#,
            "result",
            4,
            2,
            Some("Ok"),
        );
    }

    #[test]
    fn tail_value_borrows_a_shared_reference() {
        check_source(
            r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "shared",
            4,
            2,
            None,
        );
    }

    #[test]
    fn tail_value_borrows_a_mutable_reference() {
        check_source(
            r#"fn test(mut a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &mut a && b? {
        s.push('x');
        Some(s.len())
    } else {
        None
    }
}
"#,
            "unique",
            5,
            2,
            None,
        );
    }

    #[test]
    fn tail_value_copies_its_binding() {
        check_source(
            r#"fn test(a: Option<u32>, b: Option<bool>) -> Option<u32> {
    if let Some(s) = a && b? {
        Some(s)
    } else {
        None
    }
}
"#,
            "copied",
            4,
            2,
            None,
        );
    }

    fn distinct(src: &str, label: &str) {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(d.path(), label, src, true);
        assert!(log["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["fact"]["place"]["name"] == "s"));
        assert!(!svg.contains("When ? succeeds, s goes out of scope on both paths."));
        assert!(log["records"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| { r["phrase"]["ScopeAfterQuestion"].is_null() }));
    }

    #[test]
    fn old_value_at_reassignment_has_a_different_drop() {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(
            d.path(),
            "replaced",
            r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(mut s) = a && b? {
        s = String::from("replacement");
        Some(s.len())
    } else {
        None
    }
}
"#,
            true,
        );
        outcomes(
            &svg,
            log["records"].as_array().unwrap(),
            "s",
            5,
            2,
            Some("Some"),
        );
        on_dot(
            &svg,
            "s@L3:dot:",
            "Rust drops the old value in s before replacing it.",
            "old value in s dropped.",
            &["on both paths."],
        );
    }

    #[test]
    fn operator_in_a_macro_is_not_a_written_condition() {
        distinct(
            r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "expanded",
        );
    }

    #[test]
    fn one_arm_moves_the_string_instead() {
        distinct(
            r#"fn test(a: Option<String>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s)
    } else {
        None
    }
}
"#,
            "move",
        );
    }

    #[test]
    fn only_the_remaining_field_drops() {
        distinct(
            r#"fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s.0)
    } else {
        None
    }
}
"#,
            "partial",
        );
    }

    #[test]
    fn one_end_has_a_drop_flag() {
        distinct(
            r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if c { drop(s); }
        Some(1)
    } else {
        None
    }
}
"#,
            "conditional",
        );
    }

    #[test]
    fn guard_tests_before_binding() {
        distinct(
            r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    match a {
        Some(s) if b? => Some(s.len()),
        _ => None,
    }
}
"#,
            "guard",
        );
    }

    #[test]
    fn an_earlier_question_would_make_the_condition_ambiguous() {
        distinct(
            r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "earlier",
        );
    }

    #[test]
    fn two_questions_cannot_share_the_same_exit() {
        distinct(
            r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && c? {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "two",
        );
    }
}

// A StorageEnd at Return and an earlier NoPayload are different
// certificates even when their words share the parameter's boundary.
mod parameter_payload {
    use super::*;

    fn caption(
        src: &str,
        label: &str,
        name: &str,
        earlier: usize,
        more: bool,
    ) -> (String, Vec<Value>) {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(d.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        let mark = format!("{name}@L{}:dot:owner_go_out_of_scope", src.lines().count());
        let dot = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark.as_str()))
            .unwrap_or_else(|| panic!("missing {mark}"));
        let (long, short) = if earlier == 0 {
            (
                "Any String it held was moved out, so nothing is dropped.".to_owned(),
                "No String left to drop.",
            )
        } else {
            (format!("If the function reaches the end without returning early, any String in {name} has moved out, so nothing is left to drop."),
                "Without an early return, no String is left to drop.")
        };
        for (style, text) in [
            (
                replay::TEXT,
                format!("Parameter {name} goes out of scope when the function returns. {long}"),
            ),
            (
                replay::BRIEF,
                format!("{name} goes out of scope on return. {short}"),
            ),
        ] {
            let actual = dot.attribute(style).unwrap();
            if more {
                assert!(actual.starts_with(&format!("{text} When ")), "{actual}");
            } else {
                assert_eq!(actual, text, "{label} {style}");
            }
        }
        let i = records
            .iter()
            .position(|p| p["mark"] == mark && p["fact"]["kind"] == "StorageEnd")
            .unwrap();
        let j = records
            .iter()
            .position(|p| p["mark"] == mark && p["phrase"]["ArgumentPayload"].is_object())
            .unwrap();
        let proof = &records[j]["phrase"]["ArgumentPayload"];
        assert_eq!(records[i]["fact"]["place"], records[j]["fact"]["place"]);
        assert_eq!(
            records[i]["witness"],
            format!("Point(At({}))", proof["end"].as_str().unwrap())
        );
        assert_ne!(records[i]["witness"], records[j]["witness"]);
        assert_eq!(proof["earlier"].as_array().unwrap().len(), earlier);
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let other = if earlier == 0 {
            json!(["bb10[3]"])
        } else {
            json!([])
        };
        for (index, path, value) in [
            (i, "/fact/parameter", json!(false)),
            (i, "/fact/initialized", json!(false)),
            (i, "/witness", records[j]["witness"].clone()),
            (i, "/fact/place/id/local", json!(0)),
            (j, "/fact/subject/local", json!(0)),
            (j, "/fact/checked", json!(false)),
            (j, "/fact/moves", json!([])),
            (j, "/moved_string", json!(false)),
            (j, "/arm", json!("bb2[1] -> bb3[0]")),
            (j, "/phrase/ArgumentPayload/end", json!("bb999[0]")),
            (j, "/phrase/ArgumentPayload/earlier", other),
        ] {
            let mut copy = records.to_vec();
            *copy[index].pointer_mut(path).unwrap() = value;
            assert!(
                replay::audit(&doc, &svg, &copy, &copy).is_err(),
                "{index} {path}"
            );
        }
        (svg, records.clone())
    }

    #[test]
    fn empty_on_both_match_outcomes() {
        // bb4 moves the payload. bb3 has none. Both reach the same
        // drop of _1 in bb7 before Return in bb8.
        caption(r#"pub fn f(o: Option<String>) -> usize {
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
"#, "ordinary_match", "o", 0, false);
    }

    #[test]
    fn empty_after_binding_and_testing() {
        caption(r#"pub fn f(o: Option<String>, n: i32) {
    if let Some(s) = o && n > 0 {
        let t = s;
        println!("{t}");
    }
}
"#, "simple_chain", "o", 0, false);
    }

    #[test]
    fn an_earlier_question_can_preserve_the_string() {
        // c? can reach bb23 through bb5 while _1.0 still has its flag.
        // b? can also reach bb23, through bb13, after moving that String.
        // Only the bb21 claim on the ordinary path is shortened here.
        let (svg, records) = caption(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_result", "a", 2, false);
        let doc = Document::parse(&svg).unwrap();
        let key = "a@L2:dot:exit_path_drop";
        let dot = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(key))
            .unwrap();
        for attr in [replay::TEXT, replay::BRIEF] {
            let text = dot.attribute(attr).unwrap();
            assert!(text.contains("Rust checks a’s variant. For Some, Rust drops the payload only if its flag is set."), "{text}");
        }
        assert!(records.iter().any(|p| p["mark"] == key
            && p["fact"]["kind"] == "Drop"
            && p["fact"]["decision"] == "Variant"
            && p["fact"]["variant"]["variant"] == "Some"
            && p["fact"]["place"]["id"]["local"] == 1));
    }

    #[test]
    fn an_explicit_early_return_precedes_the_move() {
        caption(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if c.is_none() { return None; }
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_explicit", "a", 2, false);
    }

    #[test]
    fn two_earlier_questions_can_keep_the_string() {
        caption(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>, d: Option<u32>) -> Option<usize> {
    let _ = c?;
    let _ = d?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_result_two", "a", 3, false);
    }

    #[test]
    fn keep_the_failure_after_binding_separate() {
        let (_, records) = caption(r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "after_operand", "a", 1, true);
        assert!(records.iter().any(|p| p["fact"]["kind"] == "NoPayload"
            && p["fact"]["place"]["name"] == "a"
            && p["early_exits"][0][1] == true
            && p["label"].is_string()
            && p["moved_string"] == true));
    }

    fn keep(src: &str, name: &str) {
        let d = tempfile::tempdir().unwrap();
        let (_, log) = render_source(d.path(), name, src, true);
        let records = log["records"].as_array().unwrap();
        assert!(records.iter().any(|r| r["fact"]["place"]["name"] == "o"));
        assert!(records
            .iter()
            .all(|r| r["phrase"]["ArgumentPayload"].is_null()));
    }

    #[test]
    fn borrowing_does_not_empty_the_payload() {
        keep(r#"pub fn f(o: Option<String>) -> usize {
    match o {
        Some(ref s) => s.len(),
        None => 0,
    }
}
"#, "borrow_only");
    }

    #[test]
    fn a_guard_can_leave_the_payload_in_place() {
        keep(r#"pub fn f(o: Option<String>) -> usize {
    match o {
        Some(s) if s.is_empty() => s.len(),
        _ => 0,
    }
}
"#, "move_sometimes");
    }

    #[test]
    fn the_old_value_was_replaced() {
        keep(r#"pub fn f(mut o: Option<String>) -> usize {
    o = Some(String::new());
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
"#, "reassigned");
    }

    #[test]
    fn the_match_is_on_a_local() {
        keep(r#"pub fn f(x: Option<String>) -> usize {
    let o = x;
    match o {
        Some(s) => s.len(),
        None => 0,
    }
}
"#, "local_match");
    }

    #[test]
    fn the_option_was_moved_whole() {
        keep(r#"pub fn f(o: Option<String>) -> usize {
    let temp = o;
    match temp {
        Some(s) => s.len(),
        None => 0,
    }
}
"#, "moved_whole");
    }
}

// Only name the invocation when the whole condition operand is
// one expansion, the question it contains has a unique residual,
// and all related readings belong to that same operation.
mod question_inside_invocation {
    use super::*;

    fn check(src: &str, label: &str, written: &str, operand: &str) {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(d.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        let text = |start: &str, style| {
            let mut matches = doc.descendants().filter(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(start))
            });
            let first = matches.next().unwrap_or_else(|| panic!("missing {start}"));
            assert!(matches.next().is_none());
            first.attribute(style).unwrap().to_string()
        };
        for (style, drop) in [
            (replay::TEXT, "Its resource is dropped."),
            (replay::BRIEF, "Resource dropped."),
        ] {
            let both = text("s@L5:dot:owner_go_out_of_scope", style);
            assert_eq!(both,format!("When {written} finishes without returning early, s goes out of scope on both paths. {drop}"));
            let early = text("s@L3:dot:acquire+exit_path_drop", style);
            assert!(
                early.ends_with(&format!(
                    "When {written} returns early, s goes out of scope. {drop}"
                )),
                "{early}"
            );
            let result = text("↩@L3:fn:output", style);
            let copy = text(&format!("{operand}@L3:dot:duplicate"), style);
            let end = text("a@L8:dot:owner_go_out_of_scope", style);
            let (sentence, transfer, gone) = if style == replay::TEXT {
                ("the call to FromResidual::from_residual supplies this function’s return value.",
                 format!("The ? operator inside {written} receives a copy of {operand}."),
                 "any String in a was moved out. There's nothing left in a to drop.")
            } else {
                (
                    "FromResidual::from_residual’s result is returned.",
                    format!("Pass a copy of {operand} to ? inside {written}."),
                    "a has no String left to drop.",
                )
            };
            assert_eq!(result, format!("When {written} returns early, {sentence}"));
            assert!(
                copy.starts_with("When Rust matches Some, ") && copy.ends_with(&transfer),
                "{copy}"
            );
            assert!(
                end.ends_with(&format!("When {written} returns early on L3, {gone}")),
                "{end}"
            );
            assert!(!end.contains("? returns early"), "{end}");
        }
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let proof = |kind: &str, part: &str| {
            records
                .iter()
                .position(|p| p["phrase"][part].is_object() && p["fact"]["kind"] == kind)
                .unwrap()
        };
        let i = proof("Drop", "AfterInvocation");
        let j = proof("Drop", "InInvocation");
        let p = proof("NoPayload", "InInvocation");
        let b = proof("Handoff", "InInvocation");
        let result = proof("Result", "InInvocation");
        for k in [j, p, b, result] {
            assert_eq!(
                records[k]["phrase"]["InInvocation"],
                records[i]["phrase"]["AfterInvocation"]
            );
        }
        for (index, path, value) in [
            (i, "/phrase/AfterInvocation/written", json!("other!(wrong)")),
            (i, "/phrase/AfterInvocation/write", json!("bb999[4]")),
            (j, "/fact/flag", json!(true)),
            (j, "/witness", json!("Point(At(bb777[0]))")),
            (j, "/early_exits/0/2", json!("bb987[3]")),
            (p, "/moved_string", json!(false)),
            (p, "/fact/subject/local", json!(99)),
            (b, "/fact/delivery/definitions", json!([])),
            (b, "/fact/delivery/origin/Binding/mode", json!("Move")),
            (b, "/fact/delivery/read", json!("bb987[3]")),
            (result, "/fact/dest/id/local", json!(1)),
            (result, "/label", json!("When ? returns early, ")),
            (result, "/arm", json!("bb777[1] -> bb666[0]")),
        ] {
            let mut bad = records.to_vec();
            *bad[index].pointer_mut(path).unwrap() = value;
            assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{path}");
        }
    }

    #[test]
    fn question_exit_names_the_single_visible_invocation() {
        // _7 is a copy of _2 at bb2[5], consumed by Try::branch at
        // bb2[6]. bb7[4] writes the residual. bb8[3] drops _4 on
        // that route, bb10 and bb11 drop it on the other two.
        check(r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#, "after_macro", "check!(b)", "b");
    }

    #[test]
    fn question_exit_carries_the_actual_call_site() {
        check(
            r#"macro_rules! require { ($x:expr) => { $x? }; }
fn test(a: Option<String>, ready: Option<bool>) -> Option<usize> {
    if let Some(s) = a && require!(ready) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "macro_renamed",
            "require!(ready)",
            "ready",
        );
    }

    fn separate(src: &str, label: &str) {
        let d = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(d.path(), label, src, true);
        let records = log["records"].as_array().unwrap();
        assert!(records.iter().any(|p| p["fact"]["place"]["name"] == "s"));
        assert!(records
            .iter()
            .all(|p| p["phrase"]["AfterInvocation"].is_null()
                && p["phrase"]["InInvocation"].is_null()));
        assert!(!svg.contains("finishes without returning early, s"));
    }

    #[test]
    fn visible_question_is_outside_the_invocation() {
        separate(r#"macro_rules! check { ($x:expr) => { $x }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b)? {
        Some(s.len())
    } else {
        None
    }
}
"#, "macro_visible");
    }
}

// The rejection of a condition can have its own destructor, a
// different destructor from success, or the same destructor as
// success. A prior question does not end a binding it precedes.
mod condition_effects {
    use super::*;

    enum Effect {
        Prior(&'static str),
        More,
        Two(&'static str, &'static str),
        Fields(usize),
        Flag { keep: bool },
    }
    use Effect::*;

    fn check(src: &str, label: &str, brace: usize, effect: Effect) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        for (style, drop) in [
            (replay::TEXT, "Its resource is dropped."),
            (replay::BRIEF, "Resource dropped."),
        ] {
            let dot = |line, suffix: &str| {
                let id = format!("s@L{line}:dot:owner_go_out_of_scope{suffix}");
                let mut matches = doc
                    .descendants()
                    .filter(|n| n.attribute("data-rv-id") == Some(id.as_str()));
                let node = matches.next().unwrap_or_else(|| panic!("missing {id}"));
                assert!(matches.next().is_none());
                node.attribute(style).unwrap().to_owned()
            };
            let expected=match effect {
                Prior(q)=>format!("When {q} succeeds, s goes out of scope on both paths. {drop}"),
                More|Two(..)=>format!("If s is bound and the condition finishes without returning early, s goes out of scope. {drop}"),
                Fields(gone)=>{
                    let other=1-gone;
                    let action=if style==replay::TEXT {
                        format!("s.{gone} was moved out, so Rust drops only s.{other}. Then s goes out of scope.")
                    }else{
                        format!("s.{gone} moved out; s.{other} dropped. Then s leaves scope.")
                    };
                    format!("When b? is true, {action}")
                }
                Flag { keep }=>{
                    let action=if style==replay::TEXT{
                        format!("Rust drops s here only if c is {keep}. Then s goes out of scope.")
                    }else{
                        format!("s is dropped here only if c is {keep}. Then s leaves scope.")
                    };
                    format!("When b? is true, {action}")
                }
            };
            assert_eq!(dot(brace, ""), expected, "{label}");
            if matches!(effect, Fields(_) | Flag { .. }) {
                assert_eq!(dot(brace, "#2"), format!("When b? is false, s goes out of scope. {drop}"), "{label}");
            }
            let failure = |op| format!("When {op} fails, s goes out of scope. {drop}");
            match effect {
                Prior(q) => assert_eq!(dot(3, ""), failure(q)),
                Two(a, b) => {
                    assert_eq!(dot(2, ""), failure(a));
                    assert_eq!(dot(2, "#2"), failure(b));
                }
                _ => {
                    assert!(dot(2, "").ends_with(&format!("? fails, s goes out of scope. {drop}")))
                }
            }
        }
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let role = |name: &str| {
            records
                .iter()
                .position(|p| p["phrase"]["Condition"]["outcome"] == name)
                .unwrap()
        };
        let first = role(match effect {
            Prior(_) => "Success",
            More | Two(..) => "Finished",
            _ => "Negative",
        });
        let proof = &records[first]["phrase"]["Condition"]["condition"];
        let tests = proof["tests"].as_array().unwrap();
        let expected = if matches!(effect, More | Two(..)) {
            2
        } else {
            1
        };
        assert_eq!(tests.len(), expected);
        let reject = |i: usize, path: &str, value: Value| {
            let mut bad = records.to_vec();
            let part = bad[i]
                .pointer_mut(path)
                .unwrap_or_else(|| panic!("missing {label} {path}"));
            assert_ne!(part, &value);
            *part = value;
            assert!(
                replay::audit(&doc, &svg, &bad, &bad).is_err(),
                "{label} {path}"
            );
        };
        reject(
            first,
            "/phrase/Condition/condition/rejected",
            json!("bb777[0]"),
        );
        reject(first, "/fact/flag", json!(true));
        let accepted = if matches!(effect, Fields(_) | Flag { .. }) { role("Positive") } else { first + 1 };
        reject(accepted, "/witness", json!("Point(At(bb555[3]))"));
        for (n, t) in tests.iter().enumerate() {
            let q = &t["question"];
            if q.is_null() {
                continue;
            }
            let index = records
                .iter()
                .position(|p| {
                    p["fact"]["place"]["name"] == "s"
                        && p["witness"] == format!("Point(At({}))", q["failure"].as_str().unwrap())
                })
                .unwrap();
            reject(index, "/early_exits/0/2", json!("bb990[3]"));
            reject(index, "/fact/exit/0", json!(9876));
            reject(index, "/arm", json!("bb600[1] -> bb600[0]"));
            for (key, x) in [
                ("written", json!("other?")),
                ("write", json!("bb905[0]")),
                ("failure", json!("bb701[0]")),
            ] {
                reject(
                    first,
                    &format!("/phrase/Condition/condition/tests/{n}/question/{key}"),
                    x,
                );
            }
            if let Prior(word) = effect {
                assert_eq!(q["written"], word);
                reject(index, "/cue/Question/success", json!(true));
                reject(
                    index,
                    "/cue/Question/prior/All/0/2/Enum/choice",
                    json!("Residual"),
                );
                reject(
                    index,
                    "/cue/Question/prior/All/2/2/Enum/choice",
                    json!("Continue"),
                );
                reject(
                    first,
                    &format!("/phrase/Condition/condition/tests/{n}/question/call"),
                    json!("bb777[0]"),
                );
            }
        }
        match effect {
            Two(..) => reject(
                role("Failed"),
                "/label",
                json!("When the other test fails, "),
            ),
            Fields(_) | Flag { .. } => {
                let mid = role("Positive");
                reject(role("End"), "/witness", json!("Point(At(bb887[0]))"));
                let mut param = records.to_vec();
                param[role("End")]["fact"]["parameter"] = json!(true);
                assert!(replay::audit(&doc, &svg, &param, &param).is_err());
                reject(role("End"), "/fact/initialized", json!(false));
                reject(mid, "/fact/flag", json!(matches!(effect, Fields(_))));
                if let Flag { keep } = effect {
                    let guard = &records[mid]["phrase"]["Condition"]["guarded_move"];
                    assert_eq!(guard["value"], !keep);
                    assert_eq!(guard["tested"]["name"], "c");
                    reject(mid, "/phrase/Condition/guarded_move/value", json!(keep));
                    reject(mid, "/phrase/Condition/guarded_move/taken", json!("bb798[0]"));
                    reject(mid, "/phrase/Condition/guarded_move/tested/name", json!("d"));
                    reject(mid, "/phrase/Condition/guarded_move", Value::Null);
                }
                if let Fields(gone) = effect {
                    let child = format!("s.{gone}@L4:dot:owner_go_out_of_scope");
                    let dot = doc
                        .descendants()
                        .find(|node| node.attribute("data-rv-id") == Some(child.as_str()))
                        .expect("keep field column hover");
                    assert_eq!(
                        dot.attribute(replay::TEXT).unwrap(),
                        format!("When b? is false, s.{gone} goes out of scope with s.")
                    );
                    assert_eq!(
                        dot.attribute(replay::BRIEF).unwrap(),
                        format!("When b? is false, s.{gone} leaves scope with s.")
                    );
                    let j = records.iter().position(|p| p["mark"] == child).unwrap();
                    let link = &records[j]["fact"]["label"]["Related"];
                    assert_eq!(link["original"], records[first]["id"]);
                    assert_eq!(link["component"][1], records[first]["scope_end"]);
                    reject(j, "/fact/label/Related/component/1", json!("bb900[1]"));
                    reject(
                        j,
                        "/fact/label/Related/original",
                        records[mid]["id"].clone(),
                    );
                    reject(mid, "/fact/parts/moved", json!(false));
                    reject(mid, "/fact/parts/retained/name", json!("s.2"));
                }
            }
            _ => {}
        }
    }

    #[test]
    fn earlier_residual_precedes_the_binding() {
        // c? can return in bb5 before the move. Only the b? failure
        // writes the result in bb13 and drops this s in bb14.
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_result", 5, Prior("b?"));
    }
    #[test]
    fn the_operand_can_change() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = b?;
    if let Some(s) = a && c? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_swapped", 5, Prior("c?"));
    }
    #[test]
    fn false_after_a_question() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        Some(s.len())
    } else {
        None
    }
}
"#, "after_extra", 4, More);
    }
    #[test]
    fn false_can_bypass_the_question() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "before_extra", 4, More);
    }
    #[test]
    fn both_questions_have_own_drops() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && c? {
        Some(s.len())
    } else {
        None
    }
}
"#, "after_two", 4, Two("b?", "c?"));
    }
    #[test]
    fn both_questions_can_be_swapped() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && c? && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "two_swapped", 4, Two("c?", "b?"));
    }
    #[test]
    fn returning_first_field_drops_second() {
        check(r#"fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s.0)
    } else {
        None
    }
}
"#, "after_partial", 4, Fields(0));
    }
    #[test]
    fn returning_second_field_drops_first() {
        check(r#"fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s.1)
    } else {
        None
    }
}
"#, "partial_right", 4, Fields(1));
    }
    #[test]
    fn positive_case_uses_the_flag() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if c { drop(s); }
        Some(1)
    } else {
        None
    }
}
"#, "after_conditional", 5, Flag { keep: false });
    }
    #[test]
    fn inner_negation_keeps_the_outer_condition() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if !c { drop(s); }
        Some(1)
    } else {
        None
    }
}
"#, "conditional_reverse", 5, Flag { keep: true });
    }

    fn separate(source: &str, label: &str) {
        let dir = tempfile::tempdir().unwrap();
        let (_, log) = render_source(dir.path(), label, source, true);
        let records = log["records"].as_array().unwrap();
        assert!(records.iter().any(|p| p["fact"]["place"]["name"] == "s"));
        assert!(records.iter().all(|p| p["phrase"]["Condition"].is_null()));
    }
    #[test]
    fn an_early_return_in_the_body() {
        separate(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        if s.len()>1 { return None; }
        Some(s.len())
    } else {
        None
    }
}
"#, "early_from_body");
    }
    #[test]
    fn an_extra_residual_in_the_body() {
        separate(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        let _ = b?;
        Some(s.len())
    } else {
        None
    }
}
"#, "residual_from_body");
    }
    #[test]
    fn an_unconditional_move() {
        separate(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        drop(s);
        Some(1)
    } else {
        None
    }
}
"#, "conditional_always");
    }
    #[test]
    fn moving_and_dropping_different_parts() {
        super::outcomes_in_body::contrast(r#"fn test(a: Option<(String,String)>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? && c? {
        Some(s.0)
    } else {
        None
    }
}
"#, "two_partial");
    }
}

// An operation after a let can be skipped on false. A second occurrence
// of the same spelling must be traced to a separate, ordered branch.
mod condition_occurrences {
    use super::*;

    #[derive(Clone, Copy)]
    enum Case {
        Scalar,
        Three,
        Shadow,
        Split,
        Triple,
        Prior(&'static str),
        Twice(&'static str),
    }
    use Case::*;

    fn check(source: &str, label: &str, case: Case) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, source, true);
        let doc = Document::parse(&svg).unwrap();
        let rows = log["records"].as_array().unwrap();
        for (style, action) in [
            (replay::TEXT, "Its resource is dropped."),
            (replay::BRIEF, "Resource dropped."),
        ] {
            let dot = |line: usize, suffix: &str| {
                let id = format!("s@L{line}:dot:owner_go_out_of_scope{suffix}");
                let mut found = doc
                    .descendants()
                    .filter(|x| x.attribute("data-rv-id") == Some(id.as_str()));
                let node = found.next().unwrap_or_else(|| panic!("{label} lost {id}"));
                assert!(found.next().is_none());
                node.attribute(style).unwrap().to_owned()
            };
            let ordinary="If s is bound and the condition finishes without returning early, s goes out of scope.";
            match case {
                Scalar => {
                    let end = if style == replay::TEXT {
                        "goes out of"
                    } else {
                        "leaves"
                    };
                    assert_eq!(
                        dot(4, ""),
                        format!("When ? returns early on L2, s {end} scope. {ordinary}"),
                        "{label}"
                    );
                }
                Three => {
                    assert_eq!(dot(4, ""), format!("{ordinary} {action}"), "{label}");
                    assert_eq!(
                        dot(2, ""),
                        format!("When b? fails, s goes out of scope. {action}")
                    );
                }
                Shadow => {
                    assert_eq!(
                        dot(6, ""),
                        format!(
                            "When b? on L4 succeeds, s goes out of scope on both paths. {action}"
                        )
                    );
                    assert_eq!(
                        dot(4, ""),
                        format!("When b? on L4 fails, s goes out of scope. {action}")
                    );
                }
                Split => {
                    assert_eq!(dot(5, ""), format!("{ordinary} {action}"));
                    for line in [2, 3] {
                        assert_eq!(
                            dot(line, ""),
                            format!("When b? on L{line} fails, s goes out of scope. {action}")
                        );
                    }
                }
                Triple => {
                    assert_eq!(dot(4, ""), format!("{ordinary} {action}"));
                    for (suffix,n) in [("", "first"), ("#2","second"), ("#3","third")] {
                        assert_eq!(dot(2,suffix),format!("When the {n} b? fails, s goes out of scope. {action}"));
                    }
                }
                Prior(q) => {
                    assert_eq!(dot(5,""),format!("When the second {q} succeeds, s goes out of scope on both paths. {action}"),"{label}");
                    assert_eq!(
                        dot(3, ""),
                        format!("When {q} on L3 fails, s goes out of scope. {action}")
                    );
                }
                Twice(q) => {
                    assert_eq!(dot(4, ""), format!("{ordinary} {action}"), "{label}");
                    for (suffix,n) in [("", "first"), ("#2","second")] {
                        assert_eq!(
                            dot(2, suffix),
                            format!("When the {n} {q} fails, s goes out of scope. {action}")
                        );
                    }
                }
            }
        }
        assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
        let reject = |index: usize, path: &str, bad: Value| {
            let mut modified = rows.to_vec();
            let target = modified[index]
                .pointer_mut(path)
                .unwrap_or_else(|| panic!("{label} {path}"));
            assert_ne!(target, &bad);
            *target = bad;
            assert!(
                replay::audit(&doc, &svg, &modified, &modified).is_err(),
                "{label} {path}"
            );
        };
        let role = match case {
            Scalar => "CopyCondition",
            Three | Twice(_) | Split | Triple => "Finished",
            Shadow => "LaterLine",
            Prior(_) => "Second",
        };
        let start = rows
            .iter()
            .position(|p| p["phrase"]["Condition"]["outcome"] == role)
            .unwrap();
        let proof = &rows[start]["phrase"]["Condition"]["condition"];
        reject(
            start,
            "/phrase/Condition/condition/accepted",
            json!("bb901[1]"),
        );
        reject(
            start,
            "/phrase/Condition/condition/rejected",
            json!("bb902[1]"),
        );
        let tests = proof["tests"].as_array().unwrap();
        for (k, term) in tests.iter().enumerate() {
            let question = &term["question"];
            if question.is_null() {
                continue;
            }
            let wit = format!("Point(At({}))", question["failure"].as_str().unwrap());
            let exit = rows
                .iter()
                .position(|p| p["fact"]["place"]["name"] == "s" && p["witness"] == wit)
                .unwrap();
            reject(exit, "/early_exits/0/2", json!("bb903[1]"));
            reject(
                start,
                &format!("/phrase/Condition/condition/tests/{k}/question/failure"),
                json!("bb904[1]"),
            );
        }
        if matches!(case, Scalar) {
            assert!(rows
                .iter()
                .filter(|p| p["fact"]["place"]["name"] == "s")
                .all(|p| p["fact"]["kind"] != "Drop"));
            reject(start, "/fact/initialized", json!(false));
        }
        if matches!(case, Prior(_) | Twice(_) | Split | Triple | Shadow) {
            let refs = proof["occurrences"].as_array().unwrap();
            assert_eq!(refs.len(), if matches!(case, Triple) { 3 } else { 2 });
            assert_ne!(refs[0]["call"], refs[1]["call"]);
            assert_eq!(
                refs[0]["operand"] != refs[1]["operand"],
                matches!(case, Shadow)
            );
            reject(
                start,
                "/phrase/Condition/condition/occurrences/1/call",
                refs[0]["call"].clone(),
            );
            reject(
                start,
                "/phrase/Condition/condition/occurrences/0/operand",
                json!(700),
            );
            let hand = rows
                .iter()
                .position(|p| {
                    p["fact"]["kind"] == "Handoff"
                        && p["fact"]["delivery"]["read"] == refs[1]["call"]
                })
                .unwrap();
            reject(
                hand,
                "/fact/delivery/definitions/0",
                refs[0]["copy"].clone(),
            );
        }
    }
    #[test]
    fn copy_has_no_drop() {
        check(r#"fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c {
        Some(s)
    } else {
        None
    }
}
"#, "copy_subject", Scalar);
    }
    #[test]
    fn boolean_can_skip_the_residual() {
        check(r#"fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? {
        Some(s)
    } else {
        None
    }
}
"#, "fail_after_copy", Scalar);
    }
    #[test]
    fn copy_with_final_comparison() {
        check(r#"fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c && s > 1 {
        Some(s)
    } else {
        None
    }
}
"#, "copy_third_check", Scalar);
    }
    #[test]
    fn copied_u32() {
        check(r#"fn test(a: Option<u32>, b: Option<bool>, c: bool) -> Option<u32> {
    if let Some(s) = a && b? && c {
        Some(s)
    } else {
        None
    }
}
"#, "copy_other_type", Scalar);
    }
    #[test]
    fn another_test_after_the_bool() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? && c && s.len() > 1 {
        Some(s.len())
    } else {
        None
    }
}
"#, "more_than_two_tests", Three);
    }
    #[test]
    fn failure_in_the_middle() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? && s.len() > 1 {
        Some(s.len())
    } else {
        None
    }
}
"#, "mixed_boolean", Three);
    }
    #[test]
    fn same_spelling_on_either_side_of_the_move() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = b?;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "prior_same_operand", Prior("b?"));
    }
    #[test]
    fn same_prior_operand_renamed() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = c?;
    if let Some(s) = a && c? {
        Some(s.len())
    } else {
        None
    }
}
"#, "earlier_c", Prior("c?"));
    }
    #[test]
    fn same_spelling_twice_after_binding() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "two_same", Twice("b?"));
    }
    #[test]
    fn both_operands_renamed() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && c? && c? {
        Some(s.len())
    } else {
        None
    }
}
"#, "again_c", Twice("c?"));
    }
    #[test]
    fn shadowing_is_not_the_same_operand() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    let _ = b?;
    let b = c;
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "earlier_shadow", Shadow);
    }
    #[test]
    fn failures_on_different_lines() {
        check(concat!(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b?"#, " ", r#"
        && b? {
        Some(s.len())
    } else {
        None
    }
}
"#), "split_row", Split);
    }
    #[test]
    fn all_three_failures() {
        check(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "three_questions", Triple);
    }
    #[test]
    fn ordinary_single_question_keeps_the_success_qualifier() {
        let dir = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(dir.path(), "copy_one_check", r#"fn test(a: Option<usize>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        Some(s)
    } else {
        None
    }
}
"#, true);
        assert!(svg.contains("When ? succeeds, s goes out of scope on both paths."));
    }
    // Check the whole operand hover independently of the exit on s.
    fn ordered(source: &str, label: &str, name: &str, count: usize, together: bool) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, source, true);
        let doc = Document::parse(&svg).unwrap();
        let rows = log["records"].as_array().unwrap();
        let shape = if together {
            "duplicate+exit_path_scope_end"
        } else {
            "branch"
        };
        let id = format!("{name}@L2:dot:{shape}");
        let mut nodes = doc
            .descendants()
            .filter(|x| x.attribute("data-rv-id") == Some(id.as_str()));
        let node = nodes.next().unwrap_or_else(|| panic!("{label}: no {id}"));
        assert!(nodes.next().is_none());
        let mut explain=format!("When Rust matches Some, the first {name}? receives a copy of {name}. If it succeeds with true, the second {name}? receives a copy of {name}.");
        let mut brief=format!("On Some, pass a copy of {name} to the first {name}?. If it gives true, pass a copy of {name} to the second {name}?.");
        let any = if count == 3 {
            explain+=&format!(" If the second {name}? succeeds with true, the third {name}? receives a copy of {name}.");
            brief += &format!(
                " If the second {name}? gives true, pass a copy of {name} to the third {name}?."
            );
            "any"
        } else {
            "either"
        };
        explain += &format!(" If {any} {name}? fails, the function returns None.");
        brief += &format!(" If {any} fails, return None.");
        assert_eq!(
            node.attribute(replay::TEXT),
            Some(explain.as_str()),
            "{label}"
        );
        assert_eq!(
            node.attribute(replay::BRIEF),
            Some(brief.as_str()),
            "{label}"
        );
        let group = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r["mark"] == id)
            .collect::<Vec<_>>();
        let stride = if together { 2 } else { 1 };
        assert_eq!(group.len(), count * (stride + 1));
        assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
        let steps = group[0].1["phrase"]["RepeatedInput"]["steps"]
            .as_array()
            .unwrap();
        assert_eq!(steps.len(), count);
        for (k, step) in steps.iter().enumerate() {
            let op = &step["operation"];
            let hand = group[(k + 1) * stride - 1];
            let result = group[count * stride + k];
            assert_eq!(hand.1["fact"]["kind"], "Handoff");
            assert_eq!(result.1["fact"]["via"]["EarlyReturn"]["branch"], op["call"]);
            let at = |key: &str| format!("Point(At({}))", op[key].as_str().unwrap());
            for (key, n) in [("copy", 1), ("read", 0)] {
                assert_eq!(
                    rows.iter()
                        .filter(|p| p["body"] == hand.1["body"]
                            && p["fact"]["kind"] == "Copy"
                            && p["witness"] == at(key))
                        .count(),
                    n
                );
            }
            for (i, path, bad) in [
                (hand.0, "/fact/delivery/definitions/0", op["read"].clone()),
                (result.0, "/fact/via/EarlyReturn/branch", op["test"].clone()),
                (hand.0, "/phrase/RepeatedInput/index", json!(999)),
            ] {
                let mut changed = rows.to_vec();
                let target = changed[i].pointer_mut(path).unwrap();
                assert_ne!(target, &bad);
                *target = bad;
                assert!(
                    replay::audit(&doc, &svg, &changed, &changed).is_err(),
                    "{label} {path}"
                );
            }
        }
        // Corrupt every copy of shared evidence in lockstep.
        for (from, to) in [
            ("/operation/copy", "/operation/read"),
            ("/yes", "/no"),
            ("/operation/flow", "/operation/operand"),
        ] {
            let mut changed = rows.to_vec();
            let bad = steps[1].pointer(to).unwrap();
            for &(i, _) in &group {
                let v = changed[i]["phrase"]["RepeatedInput"]["steps"][1]
                    .pointer_mut(from)
                    .unwrap();
                assert_ne!(v, bad);
                *v = bad.clone();
            }
            assert!(
                replay::audit(&doc, &svg, &changed, &changed).is_err(),
                "{label} {from}"
            );
        }
    }

    #[test]
    fn two_ordered_inputs() {
        ordered(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "two_same", "b", 2, true);
    }
    #[test]
    fn two_ordered_inputs_renamed() {
        ordered(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && c? && c? {
        Some(s.len())
    } else {
        None
    }
}
"#, "again_c", "c", 2, true);
    }
    #[test]
    fn three_ordered_inputs() {
        ordered(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? && b? {
        Some(s.len())
    } else {
        None
    }
}
"#, "three_questions", "b", 3, true);
    }
    #[test]
    fn a_body_exit_is_not_a_third_test() {
        ordered(r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        let _ = c?;
        Some(s.len())
    } else {
        None
    }
}
"#, "body_repeats", "b", 2, true);
    }
    #[test]
    fn transfers_remain_on_their_own_marks() {
        ordered(
            r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        drop(s);
        Some(0)
    } else {
        None
    }
}
"#,
            "twice_then_consume",
            "b",
            2,
            false,
        );
    }
}

// Keep the distinction between the invocation as a whole and a single
// operand receipt. None of these expansions proves the latter.
mod expanded_exits {
    use super::*;
    fn check(src: &str, label: &str, brace: usize, call: Option<&str>, routes: usize) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        let text = |mark: &str, style| {
            let mut found = doc.descendants().filter(|x| {
                x.attribute("data-rv-id")
                    .is_some_and(|s| s.starts_with(mark))
            });
            let dot = found.next().unwrap_or_else(|| panic!("missing {mark}"));
            assert!(found.next().is_none());
            dot.attribute(style).unwrap().to_string()
        };
        for (style, drop) in [
            (replay::TEXT, "Its resource is dropped."),
            (replay::BRIEF, "Resource dropped."),
        ] {
            let actual = text(&format!("s@L{brace}:dot:owner_go_out_of_scope"), style);
            let expected=match call{
                None=>format!("If s is bound and the condition finishes without returning early, s goes out of scope. {drop}"),
                Some(written)=>format!("When {written} finishes without returning early, s goes out of scope on both paths. {drop}"),
            };
            assert_eq!(actual, expected);
            if matches!(label, "macro_more_than_once" | "macro_earlier_return") {
                let start = text("s@L3:dot:acquire+exit_path_drop", style);
                let verb = if style == replay::TEXT {
                    "now holds"
                } else {
                    "gets"
                };
                assert_eq!(start,format!("When Rust matches Some, s {verb} a String moved from the String in a. When check!(b) returns early, s goes out of scope. {drop}"));
            }
            let short = style == replay::BRIEF;
            let result = if short {
                "FromResidual::from_residual’s result is returned."
            } else {
                "the call to FromResidual::from_residual supplies this function’s return value."
            };
            match label {
                "macro_two_invocations" => {
                    let verb = if short { "gets" } else { "now holds" };
                    assert_eq!(text("s@L4:dot:acquire+exit_path_drop",style),format!("When check!(b) on L3 succeeds and Rust matches Some, s {verb} a String moved from the String in a. When check!(b) on L4 returns early, s goes out of scope. {drop}"));
                    assert_eq!(
                        text("↩@L4:fn:output", style),
                        format!("When check!(b) on L4 returns early, {result}")
                    );
                }
                "macro_more_than_once" => {
                    assert_eq!(
                        text("b@L3:dot:duplicate+exit_path_scope_end", style),
                        if short {
                            "On Some, pass a copy of b to the first ? inside check!(b). If it gives true, pass a copy of b to the second ? inside check!(b)."
                        } else {
                            "When Rust matches Some, the first ? inside check!(b) receives a copy of b. If it succeeds with true, the second ? inside check!(b) receives a copy of b."
                        }
                    );
                    assert_eq!(text("↩@L3:fn:output",style),format!("When the first ? inside check!(b) fails, {result} When the second ? inside check!(b) fails, {result}"));
                }
                "macro_earlier_return" => {
                    assert_eq!(
                        text("b@L3:dot:branch", style),
                        if short {
                            "If check!(b) reaches the ? operator, pass a copy of b to it."
                        } else {
                            "If check!(b) reaches the ? operator, that operator receives a copy of b."
                        }
                    );
                    assert_eq!(
                        text("↩@L3:fn:output", style),
                        format!("When the ? inside check!(b) fails, {result}")
                    );
                }
                _ => {}
            }
            if label == "macro_earlier_return" {
                let end = text("a@L8:dot:owner_go_out_of_scope", style);
                assert_eq!(
                    end,
                    if style == replay::TEXT {
                        "Parameter a goes out of scope when the function returns. Any String it held was moved out, so nothing is dropped."
                    } else {
                        "a goes out of scope on return. No String left to drop."
                    }
                );
            }
        }
        assert!(records
            .iter()
            .all(|p| p["phrase"]["AfterInvocation"].is_null()
                && p["phrase"]["InInvocation"].is_null()));
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
        let at = |part: &str| {
            records
                .iter()
                .position(|p| p["phrase"]["MacroExit"]["part"] == part)
                .unwrap()
        };
        let reject = |part: &str, key: &str, value: serde_json::Value| {
            let mut bad = records.to_vec();
            let v = bad[at(part)].pointer_mut(key).unwrap();
            assert_ne!(*v, value);
            *v = value;
            assert!(
                replay::audit(&doc, &svg, &bad, &bad).is_err(),
                "{part} {key}"
            );
        };
        match label {
            "macro_two_invocations" => {
                reject("PriorStore", "/cue/All/0/0", json!("bb989[1]"));
                reject("PriorStore", "/label", json!("When matching Some, "));
                reject("LaterExit", "/early_exits/0/0", json!(3));
                reject("LaterExit", "/cue/All/2/2/Enum/choice", json!("Continue"));
                reject(
                    "LaterResult",
                    "/arm",
                    records[at("PriorStore")]["arm"].clone(),
                );
                let earlier = records
                    .iter()
                    .position(|r| r["mark"].as_str().unwrap().starts_with("↩@L3:fn:output"))
                    .unwrap();
                let mut bad = records.to_vec();
                bad[earlier]["cue"]["Enum"]["source"]["local"] = json!(777);
                assert!(replay::audit(&doc, &svg, &bad, &bad).is_err());
            }
            "macro_more_than_once" => {
                reject("FirstCopy", "/fact/source/id/local", json!(800));
                reject("FirstInput", "/fact/delivery/read", json!("bb88[9]"));
                reject("NextCopy", "/arm", records[at("FirstCopy")]["arm"].clone());
                reject("NextInput", "/fact/delivery/definitions", json!([]));
                reject(
                    "FirstResult",
                    "/witness",
                    records[at("NextResult")]["witness"].clone(),
                );
                reject(
                    "NextResult",
                    "/arm",
                    records[at("FirstResult")]["arm"].clone(),
                );
            }
            "macro_earlier_return" => {
                reject(
                    "GuardedInput",
                    "/fact/delivery/origin/Binding/mode",
                    json!("Move"),
                );
                reject("GuardedInput", "/arm", json!("bb99[3] -> bb700[0]"));
                reject("GuardedResult", "/fact/callee", json!("test"));
                reject("GuardedResult", "/delivery", json!("bb703[1]"));
            }
            _ => {}
        }
        let i = at(if call.is_some() { "Both" } else { "Complete" });
        let j = at("Resource");
        let before = &records[i]["phrase"]["MacroExit"]["proof"];
        assert_eq!(before, &records[j]["phrase"]["MacroExit"]["proof"]);
        assert_eq!(before["routes"].as_array().unwrap().len(), routes);
        let store = records
            .iter()
            .position(|p| p["fact"]["kind"] == "Store" && p["fact"]["dest"]["name"] == "s")
            .unwrap();
        let early = records
            .iter()
            .position(|p| {
                p["fact"]["kind"] == "Drop"
                    && p["fact"]["place"]["name"] == "s"
                    && p["fact"]["exit"].is_array()
            })
            .unwrap();
        if matches!(label, "macro_more_than_once" | "macro_earlier_return") {
            let (first, second) = (at("Early"), at("EarlyDrop"));
            assert_ne!(
                records[first]["fact"]["exit"],
                records[second]["fact"]["exit"]
            );
            assert_eq!(
                records[first]["witness"] == records[second]["witness"],
                label == "macro_earlier_return"
            );
            for (idx, field, val) in [
                (first, "/phrase/MacroExit/proof/written", json!("inner!(b)")),
                (second, "/fact/exit", records[first]["fact"]["exit"].clone()),
                (second, "/arm", records[first]["arm"].clone()),
            ] {
                let mut bad = records.to_vec();
                *bad[idx].pointer_mut(field).unwrap() = val;
                assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{field}");
            }
        }
        if label == "macro_earlier_return" {
            for (item, pointer, bad_value) in [
                ("Parameter", "/fact/parameter", json!(false)),
                ("Parameter", "/scope_end", json!("bb800[0]")),
                ("When", "/fact/moves", json!([])),
                ("Empty", "/fact/subject/local", json!(77)),
                ("Empty", "/moved_string", json!(false)),
                ("Empty", "/witness", records[at("When")]["witness"].clone()),
            ] {
                let mut bad = records.to_vec();
                *bad[at(item)].pointer_mut(pointer).unwrap() = bad_value;
                assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{pointer}");
            }
        }
        for (index, path, value) in [
            (i, "/phrase/MacroExit/proof/written", json!("other!(b)")),
            (i, "/phrase/MacroExit/proof/routes/0/end", json!("bb800[0]")),
            (
                i,
                "/phrase/MacroExit/proof/routes/0/forks/0/test",
                json!("bb801[0]"),
            ),
            (j, "/phrase/MacroExit/part", json!("Both")),
            (j, "/fact/flag", json!(true)),
            (j, "/witness", json!("Point(At(bb888[0]))")),
            (store, "/fact/stored/read", json!("bb889[0]")),
            (store, "/fact/stored/mode", json!("Copy")),
            (store, "/fact/stored/input/projection/0/downcast", json!(0)),
            (store, "/fact/stored/input/projection/1/field", json!(1)),
            (store, "/fact/stored/input/local", json!(77)),
            (early, "/fact/exit", json!([700, 0])),
            (early, "/arm", json!("bb777[0] -> bb778[0]")),
            (early, "/fact/place/id/local", json!(777)),
        ] {
            let mut bad = records.to_vec();
            *bad[index].pointer_mut(path).unwrap() = value;
            assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{path}");
        }
    }
    #[test]
    fn inverted_bool() {
        check(r#"macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#, "macro_not", 5, Some("check!(b)"), 3)
    }
    #[test]
    fn nested_call() {
        check(r#"macro_rules! inner { ($x:expr) => { $x? }; }
macro_rules! check { ($x:expr) => { inner!($x) }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#, "macro_nested", 6, Some("check!(b)"), 3)
    }
    #[test]
    fn evaluated_argument() {
        check(
            r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b.or(Some(false))) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "macro_extra_operand",
            5,
            Some("check!(b.or(Some(false)))"),
            3,
        )
    }
    #[test]
    fn move_then_test() {
        check(r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<String>) -> Option<usize> {
    if let Some(s) = a && check!(b).is_empty() {
        Some(s.len())
    } else {
        None
    }
}
"#, "macro_moves", 5, Some("check!(b)"), 3)
    }
    #[test]
    fn prior_invocation_cannot_end_this_binding() {
        check(
            r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    let _ = check!(b);
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "macro_two_invocations",
            6,
            Some("check!(b) on L4"),
            3,
        )
    }
    #[test]
    fn further_guard() {
        check(r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) && s.is_empty() {
        Some(s.len())
    } else {
        None
    }
}
"#, "macro_guard", 5, None, 4)
    }
    #[test]
    fn two_operators_inside_one_call() {
        check(
            r#"macro_rules! check { ($x:expr) => { $x? && $x? }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "macro_more_than_once",
            5,
            None,
            5,
        )
    }
    #[test]
    fn early_return_before_the_operator() {
        check(
            r#"macro_rules! check { ($x:expr) => { { if $x.is_none() { return None; } $x? } }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
            "macro_earlier_return",
            5,
            None,
            4,
        )
    }

    #[test]
    fn pure_invocation_has_no_residual() {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), "macro_pure", r#"macro_rules! check { ($x:expr) => { $x.unwrap_or(false) }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        assert!(records.iter().all(|p| p["phrase"]["MacroExit"].is_null()));
        assert!(records
            .iter()
            .any(|p| p["fact"]["place"]["name"] == "s" && p["phrase"] == "EitherScope"));
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    }
    fn decline(src: &str, label: &str) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let records = log["records"].as_array().unwrap();
        assert!(records.iter().any(|p| p["fact"]["place"]["name"] == "s"));
        assert!(records.iter().all(|p| p["phrase"]["MacroExit"].is_null()));
        assert!(!svg.contains("When check!(b) finishes without returning early, s"));
        assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
    }
    #[test]
    fn distinct_calls_leave_different_conditions() {
        decline(
            r#"macro_rules! check { ($x:expr) => { $x? }; }
fn test(a:Option<String>,b:Option<bool>,c:Option<bool>)->Option<usize>{
    if let Some(s)=a && check!(b) && check!(c) {
        Some(s.len())
    }else{None}
}
"#,
            "two_macros",
        );
    }
    #[test]
    fn a_line_number_must_disambiguate_the_call() {
        decline(
            r#"macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a:Option<String>,b:Option<bool>)->Option<usize>{
    let _=check!(b); if let Some(s)=a && check!(b) {
        Some(s.len())
    }else{None}
}
"#,
            "same_row_macros",
        );
    }
    #[test]
    fn a_body_question_has_another_origin() {
        decline(
            r#"macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a:Option<String>,b:Option<bool>,c:Option<usize>)->Option<usize>{
    if let Some(s)=a && check!(b) {
        Some(c?+s.len())
    }else{None}
}
"#,
            "macro_then_question",
        );
    }
    #[test]
    fn a_consumed_binding_has_no_common_live_drop() {
        decline(
            r#"macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a:Option<String>,b:Option<bool>)->Option<usize>{
    if let Some(s)=a && check!(b) {
        drop(s);
        Some(1)
    }else{None}
}
"#,
            "macro_then_move",
        );
    }
}

// Check complete physical marks in both styles. The coincident marks
// are combined by the viewer and must agree word for word.
mod outcomes_in_body {
    use super::*;
    fn check(src: &str, label: &str, body: bool) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, src, true);
        let doc = Document::parse(&svg).unwrap();
        let rows = log["records"].as_array().unwrap();
        for (style, action) in [
            (replay::TEXT, "Its resource is dropped."),
            (replay::BRIEF, "Resource dropped."),
        ] {
            let dot = |line: usize, name: &str| {
                let id = format!("s@L{line}:dot:{name}");
                let mut found = doc
                    .descendants()
                    .filter(|x| x.attribute("data-rv-id") == Some(&id));
                let node = found.next().unwrap_or_else(|| panic!("{label} lost {id}"));
                assert!(found.next().is_none());
                node.attribute(style).unwrap().to_string()
            };
            let end = "owner_go_out_of_scope";
            if body {
                let verb = if style == replay::TEXT {
                    "now holds"
                } else {
                    "gets"
                };
                assert_eq!(dot(2,"acquire+exit_path_drop+branch"),format!("When Rust matches Some, s {verb} a String moved from the String in a. When the second b? fails, s goes out of scope. {action}"));
                assert_eq!(
                    dot(2, end),
                    format!("When the first b? fails, s goes out of scope. {action}")
                );
                assert_eq!(
                    dot(3, "exit_path_drop"),
                    format!("When c? fails, s goes out of scope. {action}")
                );
                assert_eq!(dot(5,end),format!("If s is bound and the function reaches the end without returning early, s goes out of scope. {action}"));
            } else {
                assert_eq!(dot(5,end),"When the condition is true, s goes out of scope.");
                assert_eq!(dot(5,&format!("{end}#2")),format!("If s is bound and the condition is false, s goes out of scope. {action}"));
                for (suffix,n) in [("", "first"), ("#2","second")] {
                    assert_eq!(
                        dot(2, &format!("{end}{suffix}")),
                        format!("When the {n} b? fails, s goes out of scope. {action}")
                    );
                }
                assert_eq!(
                    dot(3, "move"),
                    if style == replay::TEXT {
                        "On this path, s’s resource has moved into drop. You can’t use s."
                    } else {
                        "On this path, s moved into drop. Unusable."
                    }
                );
            }
        }
        assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
        let role = |s: &str| {
            rows.iter()
                .position(|p| p["phrase"]["Condition"]["outcome"] == s)
                .unwrap()
        };
        let ordinary = role(if body { "AfterBody" } else { "Rejected" });
        let proof = &rows[ordinary]["phrase"]["Condition"]["condition"];
        let first = &proof["tests"][0]["question"];
        let second = &proof["tests"][1]["question"];
        assert_ne!(first["write"], second["write"]);
        assert_ne!(first["failure"], second["failure"]);
        let mutate = |index: usize, path: &str, value: serde_json::Value| {
            let mut bad = rows.to_vec();
            let target = bad[index].pointer_mut(path).unwrap();
            assert_ne!(*target, value);
            *target = value;
            assert!(replay::audit(&doc, &svg, &bad, &bad).is_err(), "{path}");
        };
        mutate(
            ordinary,
            "/phrase/Condition/condition/tests/0/question/write",
            second["write"].clone(),
        );
        mutate(ordinary, "/arm", json!("bb991[0] -> bb992[0]"));
        let failures = rows
            .iter()
            .enumerate()
            .filter(|(_, p)| p["fact"]["place"]["name"] == "s" && p["fact"]["exit"].is_array())
            .collect::<Vec<_>>();
        assert_eq!(failures.len(), if body { 3 } else { 2 });
        for (n, _) in failures {
            mutate(n, "/early_exits/0/2", json!("bb998[0]"));
            mutate(n, "/fact/scope_resource", json!(false));
        }
        if body {
            let store = rows
                .iter()
                .position(|p| p["fact"]["kind"] == "Store" && p["fact"]["dest"]["name"] == "s")
                .unwrap();
            mutate(store, "/fact/stored/read", json!("bb999[0]"));
            mutate(store, "/fact/stored/input/local", json!(998));
            let tail = &proof["interior"]["Question"];
            assert_eq!(second["failure"], tail["failure"]);
            assert_ne!(second["write"], tail["write"]);
            mutate(
                role("SecondFailure"),
                "/phrase/Condition/outcome",
                json!("FirstFailure"),
            );
            let late = rows
                .iter()
                .position(|p| p["mark"] == "s@L3:dot:exit_path_drop")
                .unwrap();
            mutate(late, "/cue/Question/call", second["call"].clone());
        } else {
            let movement = rows
                .iter()
                .position(|p| p["mark"] == "s@L3:dot:move")
                .unwrap();
            mutate(movement, "/fact/source/id/local", json!(808));
            mutate(movement, "/witness", json!("Point(At(bb992[1]))"));
            mutate(role("Spent"), "/fact/initialized", json!(false));
        }
    }
    #[test]
    fn two_operations_can_reach_one_end() {
        check(
            r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        let _ = c?;
        Some(s.len())
    } else {
        None
    }
}
"#,
            "body_repeats",
            true,
        );
    }
    #[test]
    fn a_move_changes_only_the_accepted_path() {
        check(
            r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && b? {
        drop(s);
        Some(0)
    } else {
        None
    }
}
"#,
            "twice_then_consume",
            false,
        );
    }
    pub(super) fn contrast(source: &str, label: &str) {
        let dir = tempfile::tempdir().unwrap();
        let (svg, log) = render_source(dir.path(), label, source, true);
        let doc = Document::parse(&svg).unwrap();
        let rows = log["records"].as_array().unwrap();
        let spent = label == "before_conflict";
        let guard = label == "partial_under_guard";
        let key = if spent {
            "s@L5:dot:owner_go_out_of_scope"
        } else {
            "s@L4:dot:owner_go_out_of_scope"
        };
        let nodes = [key.to_string(), format!("{key}#2")].map(|key| {
            let mut found = doc.descendants().filter(|x| x.attribute("data-rv-id") == Some(&key));
            let node = found.next().unwrap_or_else(|| panic!("missing {key}"));
            assert!(found.next().is_none());
            node
        });
        for (style, drop, leave) in [
            (
                replay::TEXT,
                "Its resource is dropped.",
                "Then s goes out of scope.",
            ),
            (replay::BRIEF, "Resource dropped.", "Then s leaves scope."),
        ] {
            let explain = style == replay::TEXT;
            let (expected, rejected) = if guard {
                let tail = if explain {
                    "If s.0.is_empty() is true, s.1 was moved out, so Rust drops only s.0. If it is false, s.0 was moved out, so Rust drops only s.1."
                } else {
                    "If s.0.is_empty() is true, s.1 moved out and s.0 is dropped. If it is false, s.0 moved out and s.1 is dropped."
                };
                (format!("When b? is true, Rust checks which fields s still holds. {tail} {leave}"),
                    format!("When b? is false, s goes out of scope. {drop}"))
            } else {
                let accepted = if spent {
                    "s goes out of scope.".to_string()
                } else if explain {
                    format!("s.0 was moved out, so Rust drops only s.1. {leave}")
                } else {
                    format!("s.0 moved out; s.1 dropped. {leave}")
                };
                (format!("When the condition is true, {accepted}"),
                    format!("If s is bound and the condition is false, s goes out of scope. {drop}"))
            };
            assert_eq!(nodes[0].attribute(style).unwrap(), expected);
            assert_eq!(nodes[1].attribute(style).unwrap(), rejected);
        }
        assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
        let pos = |role: &str| {
            rows.iter()
                .position(|p| p["phrase"]["Condition"]["outcome"] == role)
                .unwrap()
        };
        let alter = |i: usize, path: &str, value: serde_json::Value| {
            let mut bad = rows.to_vec();
            let slot = bad[i]
                .pointer_mut(path)
                .unwrap_or_else(|| panic!("{label} {i} missing {path}"));
            assert_ne!(*slot, value);
            *slot = value;
            assert!(
                replay::audit(&doc, &svg, &bad, &bad).is_err(),
                "{label} {i} {path}"
            );
        };
        let denied = pos(if spent { "Rejected" } else { "Negative" });
        let accepted = pos(if spent { "Spent" } else { "Positive" });
        assert_ne!(rows[denied]["witness"], rows[accepted]["witness"]);
        alter(denied, "/fact/scope_resource", json!(false));
        alter(accepted, "/arm", json!("bb991[0] -> bb992[0]"));
        alter(
            denied,
            "/phrase/Condition/condition/tests/0/yes",
            json!("bb994[0]"),
        );
        let mut count = 0;
        for (i, p) in rows.iter().enumerate() {
            if p["fact"]["place"]["name"] == "s" && p["fact"]["exit"].is_array() {
                alter(i, "/early_exits/0/2", json!("bb997[1]"));
                alter(i, "/departure", json!("bb997[1]"));
                count += 1;
            }
        }
        assert_eq!(count, if guard || spent { 1 } else { 2 });
        if spent {
            alter(accepted, "/fact/initialized", json!(false));
            let n = rows
                .iter()
                .position(|p| p["fact"]["kind"] == "Consumed" && p["fact"]["source"]["name"] == "s")
                .unwrap();
            alter(n, "/fact/source/id/local", json!(404));
            return;
        }
        alter(pos("End"), "/fact/initialized", json!(false));
        alter(accepted, "/scope_end", json!("bb994[0]"));
        if guard {
            alter(accepted, "/fact/field_flag/projection/0/field", json!(1));
            alter(accepted, "/parts/0/action", json!("Skip"));
            alter(accepted, "/parts/1/guard", serde_json::Value::Null);
            alter(accepted, "/parts/1/place/projection/0/field", json!(0));
            for (i, p) in rows.iter().enumerate() {
                match p["fact"]["kind"].as_str() {
                    Some("Move")
                        if p["fact"]["source"]["id"]["local"]
                            == rows[denied]["fact"]["place"]["id"]["local"] =>
                    {
                        alter(i, "/fact/source/id/projection/0/field", json!(42));
                        alter(i, "/arm", json!("bb998[0] -> bb999[0]"));
                    }
                    Some("Borrow") => alter(i, "/fact/to/Call/callee", json!("other")),
                    Some("End") if p["fact"]["returning"]["Named"] == "is_empty" => {
                        alter(i, "/fact/loan/issue", json!("bb777[1]"))
                    }
                    _ => {}
                }
            }
        } else {
            let key = "s.0@L4:dot:owner_go_out_of_scope";
            let mut found = doc
                .descendants()
                .filter(|n| n.attribute("data-rv-id") == Some(key));
            let child = found.next().unwrap();
            assert!(found.next().is_none());
            assert_eq!(
                child.attribute(replay::TEXT),
                Some("If s is bound and the condition is false, s.0 goes out of scope with s.")
            );
            assert_eq!(
                child.attribute(replay::BRIEF),
                Some("If s is bound and the condition is false, s.0 leaves scope with s.")
            );
            let field = rows.iter().position(|p| p["mark"] == key).unwrap();
            let link = &rows[field]["fact"]["label"]["Related"];
            assert_eq!(link["original"], rows[denied]["id"]);
            assert_eq!(link["component"][1], rows[denied]["scope_end"]);
            assert!(rows[denied]["arm"].is_null() && rows[field]["arm"].is_null());
            assert_eq!(rows[field]["witness"], rows[denied]["witness"]);
            alter(
                field,
                "/fact/label/Related/original",
                rows[accepted]["id"].clone(),
            );
            alter(
                field,
                "/fact/label/Related/component/0/id/projection/0/field",
                json!(1),
            );
            alter(field, "/fact/label/Related/component/1", json!("bb999[0]"));
            alter(field, "/witness", rows[accepted]["witness"].clone());
            alter(accepted, "/parts/0/action", json!("Skip"));
            let taken = rows
                .iter()
                .position(|q| {
                    q["fact"]["kind"] == "PartTaken"
                        && q["fact"]["place"] == rows[denied]["fact"]["place"]
                        && q["fact"]["part"] == link["component"][0]
                })
                .unwrap();
            alter(taken, "/fact/part/id/projection/0/field", json!(1));
            // In the NLL MIR, b? and c? each continue with a bool.
            // Either false edge reaches the same whole drop, while
            // the second true edge enters the move of field zero.
            let proof = &rows[denied]["phrase"]["Condition"]["condition"];
            let tests = proof["tests"].as_array().unwrap();
            assert_eq!(tests.len(), 2);
            assert_eq!(proof["rejected"], "bb20[0]");
            assert_eq!(rows[field]["witness"], "Point(At(bb20[0]))");
            assert_eq!(rows[denied]["scope_end"], "bb21[0]");
            assert_ne!(tests[0]["split"], tests[1]["split"]);
            assert_ne!(tests[0]["no"], tests[1]["no"]);
            for (i, word, split, no, yes) in [
                (0, "b?", "bb6[4]", "bb10[0]", "bb9[0]"),
                (1, "c?", "bb14[4]", "bb18[0]", "bb17[0]"),
            ] {
                let test = &tests[i];
                assert_eq!(test["question"]["written"], word);
                assert_eq!(test["split"], split);
                assert_eq!(test["no"], no);
                assert_eq!(test["yes"], yes);
                let path = format!("/phrase/Condition/condition/tests/{i}/no");
                alter(denied, &path, json!(yes));
                // Even a consistent edit across all three receipts
                // must not let one false edge stand for both.
                for wrong in [json!(yes), tests[1 - i]["no"].clone()] {
                    let mut bad = rows.to_vec();
                    for p in [denied, accepted, pos("End")] {
                        *bad[p].pointer_mut(&path).unwrap() = wrong.clone();
                    }
                    assert!(
                        replay::audit(&doc, &svg, &bad, &bad).is_err(),
                        "{word} false edge"
                    );
                }
            }
            alter(accepted, "/fact/parts/moved", json!(false));
            alter(
                accepted,
                "/fact/parts/retained/id/projection/0/field",
                json!(0),
            );
        }
    }
    #[test]
    fn a_false_first_term_keeps_the_whole_value() {
        contrast(
            r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && c && b? {
        drop(s);
        Some(1)
    } else {
        None
    }
}
"#,
            "before_conflict",
        );
    }
    #[test]
    fn a_field_guard_sends_the_other_field_to_the_return_value() {
        contrast(
            r#"fn test(a: Option<(String,String)>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        if s.0.is_empty() { Some(s.1) } else { Some(s.0) }
    } else {
        None
    }
}
"#,
            "partial_under_guard",
        );
    }
}
