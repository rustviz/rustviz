//! In core::result, FromResidual returns Err(From::from(e)). The
//! reflexive impl of From<T> for T returns t unchanged. This says
//! nothing about a different error type or an unrelated parse method.
use super::*;

const FULL: &str = "If parsing fails, ? moves the error into the Err returned to the caller.";
const BRIEF: &str = "On failure, ? moves the error into the returned Err.";
const LATER: &str = "When one ? succeeds and the next fails, ";

fn check(svg: &str, mark: &str, earlier: bool) {
    let doc = Document::parse(svg).unwrap();
    let mut at = doc
        .descendants()
        .filter(|e| e.attribute("data-rv-id") == Some(mark));
    let node = at.next().unwrap_or_else(|| panic!("{mark}"));
    assert!(at.next().is_none());
    let (full, brief) = if earlier {
        (
            format!("{LATER}? moves the error into the Err returned to the caller."),
            format!("{LATER}? moves the error into the returned Err."),
        )
    } else {
        (FULL.to_owned(), BRIEF.to_owned())
    };
    assert_eq!(
        node.attribute(replay::TEXT).unwrap(),
        format!("The result of parse moves to the ? operator. {full}")
    );
    assert_eq!(
        node.attribute(replay::BRIEF).unwrap(),
        format!("Move from parse’s result to the ? operator. {brief}")
    );
}

#[test]
fn string_operand_and_literal_move_the_identity_error() {
    let d = tempfile::tempdir().unwrap();
    for name in ["c9_07_question_result_string", "x10_existing_question_mark"] {
        let (svg, a) = render_with_census(d.path(), name, true);
        check(&svg, "parse>n@L2:fn:copy", false);
        let r = a["records"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["explain"] == FULL)
            .unwrap();
        assert_eq!(r["brief"], BRIEF);
        assert_eq!(r["witness"], "Edge(bb6[4], bb7[0])");
        assert_eq!(r["route"][2], "bb6[1]");
        for (key, start, len) in [
            ("qualifier", "range", "If parsing fails, ".len()),
            ("brief_qualifier", "brief_range", "On failure, ".len()),
        ] {
            let i = r[start][0].as_u64().unwrap();
            assert_eq!(r[key], json!([i, i + len as u64]));
        }
    }
}

#[test]
fn second_parse_retains_the_first_success_on_the_error_move() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_with_census(d.path(), "x15_question_in_main_style", true);
    check(&svg, "parse>x@L4:fn:copy", false);
    check(&svg, "parse>y@L5:fn:copy", true);
}

#[test]
fn parse_error_requires_the_actual_inherent_method_and_the_same_error_type() {
    let source = r#"
use std::num::ParseIntError;
pub struct Different(ParseIntError);
impl From<ParseIntError> for Different {
    fn from(e: ParseIntError) -> Self { Different(e) }
}
pub fn changed(s: &str) -> Result<i32,Different> {
    let n: i32 = s.parse()?;
    Ok(n)
}
pub struct Input;
impl Input { fn parse(self) -> Result<i32,ParseIntError> { Ok(3) } }
pub fn other(a: Input) -> Result<i32,ParseIntError> {
    let b = a.parse()?;
    Ok(b)
}
pub fn same(s: &str) -> Result<i32,ParseIntError> {
    let z: i32 = s.parse()?;
    Ok(z)
}
"#;
    let d = tempfile::tempdir().unwrap();
    let (svg, a) = render_source(d.path(), "three_parses", source, true);
    let failures: Vec<_> = a["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["fact"]["via"]["EarlyReturn"]["family"] == "Result")
        .collect();
    assert_eq!(failures.len(), 3);
    let old = failures
        .iter()
        .filter(|r| {
            r["explain"] == "If the result is Err, ? returns an error to the caller."
                && r["brief"] == "If the result is Err, ? returns Err."
        })
        .count();
    assert_eq!(old, 2);
    check(&svg, "parse>z@L18:fn:copy", false);
}
