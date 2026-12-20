//! The holder, its selected field and the parent all matter. Sibling
//! fields remain usable. Test the center and both sides of the stroke.
use super::*;

fn conflict(src: &str, error: Option<&str>) {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("try.rs"), src).unwrap();
    let result = Command::new("rustc")
        .current_dir(d.path())
        .args([
            "--crate-type=lib",
            "--edition=2024",
            "-Awarnings",
            "--emit=metadata",
            "try.rs",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.success(), error.is_none(), "{stderr}");
    if let Some(code) = error {
        assert!(stderr.contains(code), "{stderr}");
    }
}

fn check(svg: &str, p: &str, field: &str, s: &str, range: &str, declared: Option<u32>) {
    let doc = Document::parse(svg).unwrap();
    let id = format!("{p}@L{range}:branch_line:partial_privilege");
    for suffix in ["", "/side1", "/side2"] {
        let mark = format!("{id}{suffix}");
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(mark.as_str()))
            .unwrap_or_else(|| panic!("{mark}"));
        assert!(
            n.attribute("class")
                .unwrap_or_default()
                .split_ascii_whitespace()
                .any(|k| k == "tooltip-trigger"),
            "{mark}"
        );
        for (attr, lead) in [
            (
                replay::TEXT,
                format!("While {s} borrows the String in {field} immutably, "),
            ),
            (
                replay::BRIEF,
                format!("During {s}’s immutable borrow of the String in {field}, "),
            ),
        ] {
            let text = n.attribute(attr).unwrap();
            assert!(
                text.starts_with(&format!(
                    "{lead}you can’t move, replace or mutably borrow {p}"
                )),
                "{mark} {attr} {text}"
            );
            let tail = if attr == replay::TEXT {
                " or reassign that part."
            } else {
                "."
            };
            let declaration = match declared {
                Some(line) if attr == replay::TEXT => format!(" {s} was declared on L{line}."),
                Some(line) => format!(" {s} from L{line}."),
                None => String::new(),
            };
            assert_eq!(
                text,
                format!("{lead}you can’t move, replace or mutably borrow {p}{tail}{declaration}")
            );
            assert!(text.split_whitespace().count() <= 25, "{mark} {text}");
        }
    }
}

#[test]
fn if_let_reference_blocks_only_the_borrowed_owner() {
    let source = r#"pub fn f(mut maybe: Option<String>) {
    if let Some(s) = &maybe {
        println!("{s}");
    }
    if let Some(ref s) = maybe {
        println!("{s}");
    }
    maybe = None;
}"#;
    for (change, error) in [
        ("maybe = None;", "E0506"),
        ("drop(maybe);", "E0505"),
        ("maybe.take();", "E0502"),
    ] {
        conflict(
            &source.replace(
                "Some(ref s) = maybe {",
                &format!("Some(ref s) = maybe {{ {change}"),
            ),
            Some(error),
        );
    }
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "if_let", source, true);
    check(&svg, "maybe", "maybe", "s", "5-6", Some(5));
    // The earlier explicit borrow really covers the entire Option.
    let doc = Document::parse(&svg).unwrap();
    let first = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some("maybe@L2-3:branch_line:partial_privilege"))
        .unwrap();
    for attr in [replay::TEXT, replay::BRIEF] {
        let words = first.attribute(attr).unwrap();
        assert!(
            words.contains("immutable borrow")
                && words.contains("maybe")
                && !words.contains("String in"),
            "{words}"
        );
    }
}

#[test]
fn match_reference_and_guard_keep_the_restriction() {
    for guard in ["", " if s.len()>1"] {
        let src = r#"pub fn f(mut maybe: Option<String>) {
    match maybe {
        Some(ref s)GUARD => {
            println!("{s}");
        }
        _ => ()
    }
    maybe = None;
}"#
        .replace("GUARD", guard);
        conflict(
            &src.replace("println!", "maybe = None; println!"),
            Some("E0506"),
        );
        let d = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(d.path(), "ref_arm", &src, true);
        check(&svg, "maybe", "maybe", "s", "3-4", None);
    }
}

#[test]
fn projected_option_keeps_the_disjoint_field_usable() {
    let src = r#"pub fn f(mut p: (Option<String>, String)) {
    if let (Some(ref t), _) = p {
        p.1.clear();
        println!("{t}");
    }
}"#;
    conflict(src, None);
    conflict(&src.replace("p.1.clear();", "p.0 = None;"), Some("E0506"));
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "ref_field", src, true);
    check(&svg, "p.0", "p.0", "t", "2-4", None);
}
