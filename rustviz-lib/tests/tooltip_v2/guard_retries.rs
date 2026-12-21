//! The first failure reaches both outcomes of the next guard. Only
//! the second success takes the String on this arm.
use super::*;

#[test]
fn the_second_guard_names_its_own_take() {
    // Inspecting item in the second guard or taking it on the
    // subsequent fallback compiles. A whole read on success is E0382.
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), "guard_retry", SOURCE, false);
    let doc = Document::parse(&svg).unwrap();
    let id = "item@L7:dot:static_lend+static_reacquire+move";
    let dot = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap();
    for (style, claim) in [
        (
            replay::TEXT,
            "moving the String in item out means you can’t use item as a whole.",
        ),
        (
            replay::BRIEF,
            "the String in item moved out. You can’t use item as a whole.",
        ),
    ] {
        let text = dot
            .attribute(style)
            .unwrap()
            .replace("&lt;", "<")
            .replace("&gt;", ">");
        let cue = "On each pass where s.len() > 4, ";
        assert!(text.contains(&format!("{cue}{claim}")), "{text}");
        assert_eq!(text.matches(cue).count(), 1, "{text}");
        assert!(
            text.starts_with("On each pass where matching Some and (s.len() < 3) is false, "),
            "{text}"
        );
        assert!(text.contains("In this guard, s refers to s(L7)."), "{text}");
        let fail = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some("item@L7:dot:conditional_release"))
            .unwrap();
        let failure = fail.attribute(style).unwrap();
        assert!(
            failure.contains("ends") && !failure.contains("moved") && !failure.contains(cue),
            "{failure}"
        );
    }
    let take = log["records"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["mark"] == id && r["fact"]["kind"] == "PartTaken")
        .unwrap();
    let chain = take["cue"]["All"].as_array().unwrap();
    assert_eq!(chain.len(), 4);
    for (term, source, pass) in [(2, "s.len() < 3", false), (3, "s.len() > 4", true)] {
        let comparison = &chain[term][2]["Comparison"];
        assert_eq!(comparison["value"], pass);
        assert_eq!(comparison["written"], source);
    }
}

const SOURCE: &str = r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) if s.len() > 4 => s,
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#;

#[test]
fn the_second_guard_controls_the_implicit_clone_receiver() {
    let source = SOURCE
        .replace("match item {", "match &item {")
        .replace("> 4 => s,", "> 4 => s.clone(),");
    clone_receiver("match_reference_retry", &source);
}

#[test]
fn the_second_guard_controls_the_explicit_clone_receiver() {
    let source = SOURCE.replace(
        "Some(s) if s.len() > 4 => s,",
        "Some(ref s) if s.len() > 4 => s.clone(),",
    );
    clone_receiver("reference_pattern_retry", &source);
}

fn clone_receiver(key: &str, source: &str) {
    // The true edge reborrows the holder for Clone. On failure
    // that holder is dead at the entry to the opposite leg. Both
    // legs end its storage, after the call or before the wildcard.
    let dir = tempfile::tempdir().unwrap();
    let (svg, log) = render_source(dir.path(), key, source, false);
    let doc = Document::parse(&svg).unwrap();
    let mut matches = doc.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|id| id.contains("@L7:dot:acquire+"))
            && n.attribute(replay::TEXT)
                .is_some_and(|words| words.contains("s(L7) goes out of scope on both paths."))
    });
    let dot = matches.next().expect("second guarded reference");
    assert!(matches.next().is_none());
    let yes = "On each pass where s.len() > 4, ";
    let no = "If the guard fails on L7, ";
    for (style, borrowed, current, branch) in [
        (
            replay::TEXT,
            "the immutable borrow of *s(L7) starts here.",
            "this is the last direct use of the current reference in s(L7).",
            "there are no more direct uses of the current reference in s(L7).",
        ),
        (
            replay::BRIEF,
            "*s(L7) borrowed (immutable).",
            "last direct use of the current reference in s(L7).",
            "no more direct uses of the current reference in s(L7).",
        ),
    ] {
        let text = dot
            .attribute(style)
            .unwrap()
            .replace("&lt;", "<")
            .replace("&gt;", ">");
        assert_eq!(text.matches(yes).count(), 2, "{text}");
        assert!(text.contains(&format!("{yes}{borrowed}")), "{text}");
        assert!(text.contains(&format!("{yes}{current}")), "{text}");
        assert!(text.contains(&format!("{no}{branch}")), "{text}");
        assert!(text.contains("On each pass where matching Some and (s.len() < 3) is false, the guard borrows s(L7) immutably for s"),"{text}");
        assert!(
            text.contains("s(L7) goes out of scope on both paths."),
            "{text}"
        );
        assert!(text.contains("In this guard, s refers to s(L7)."), "{text}");
    }
    let id = dot.attribute("data-rv-id").unwrap();
    let mut limits = 0;
    for r in log["records"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["mark"] == id && r["fact"]["kind"] == "DirectLimit")
    {
        let terms = r["cue"]["All"].as_array().unwrap();
        assert_eq!(terms.len(), 4);
        assert_eq!(terms[2][2]["Comparison"]["value"], false);
        assert_eq!(terms[3][2]["Comparison"]["written"], "s.len() > 4");
        assert_eq!(
            terms[3][2]["Comparison"]["value"],
            r["fact"]["limit"] == "Current"
        );
        limits += 1;
    }
    assert_eq!(limits, 2);
    let rows = log["records"].as_array().unwrap();
    let i = rows
        .iter()
        .position(|r| r["mark"] == id && r["fact"]["limit"] == "Branch")
        .unwrap();
    assert_eq!(rows[i]["retry_guard"], 7);
    assert_eq!(replay::audit(&doc, &svg, rows, rows), Ok(()));
    // Even if an incorrect certificate were treated as trusted, the
    // final attachment check must reject a different line or leg.
    for mutation in 0..3 {
        let mut wrong = rows.clone();
        match mutation {
            0 => wrong[i]["retry_guard"] = Value::from(6),
            1 => wrong[i]["cue"]["All"][3][2]["Comparison"]["value"] = Value::from(true),
            _ => wrong[i]["fact"]["holder"]["id"]["local"] = Value::from(99),
        }
        assert!(replay::audit(&doc, &svg, &wrong, &wrong).is_err());
    }
}
