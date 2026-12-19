//! Check both visible styles on the scope dot. Also compile the edits
//! that distinguish an in-scope binding from a reserved MIR slot.
use super::*;

fn probe(src: &str, error: Option<&str>) {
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
    let first = "When ? returns early on L4, Rust hasn’t bound x yet.";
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
        "When ? returns early on L5, x goes out of scope.",
        "When ? returns early on L5, x leaves scope.",
        &[],
    );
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
    on_dot(
        svg,
        mark,
        &format!("{subject} goes out of scope. Its value is dropped. {detail}"),
        &format!("{subject} goes out of scope. Value dropped. {detail}"),
        &["resource", "Resource", "Nothing to drop", "Rust skips"],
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
fn no_resource_inference_from_outer_some_or_a_join() {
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
            &format!("{name} goes out of scope. Its value is dropped."),
            &format!("{name} goes out of scope. Value dropped."),
            &["resource", "Resource", "no fields to drop"],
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
        (12, "Its value is dropped.", "Value dropped."),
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
    enum_dot(&svg, "x@L7:dot:", "x", "Rust runs its Drop implementation.");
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
        "t goes out of scope. Its value is dropped.",
        "t goes out of scope. Value dropped.",
        &["resource", "Resource", "has no fields", "No field of"],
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
        "When o.is_none() is true, o goes out of scope. Its value is dropped.",
        "When o.is_none() is true, o goes out of scope. Value dropped.",
        &["resource", "Resource", "has no fields"],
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
        "When ? takes the early exit, b’s value is dropped when the function returns.",
        "When ? takes the early exit, b dropped on return.",
        &["resource", "Resource", "has no fields"],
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
        json!([
            "bb5[4]", "bb6[0]", "bb6[1]", "bb6[2]", "bb27[0]", "bb27[1]", "bb28[0]", "bb28[1]"
        ])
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
        "x goes out of scope on both paths. Its value is dropped.",
        "x goes out of scope on both paths. Value dropped.",
        &["resource", "Resource", "has no fields"],
    );
}

#[test]
fn optional_field_is_not_a_guaranteed_resource() {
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
            &format!("{name} goes out of scope. Its value is dropped."),
            &format!("{name} goes out of scope. Value dropped."),
            &["resource", "Resource", "has no fields"],
        );
    }
}
