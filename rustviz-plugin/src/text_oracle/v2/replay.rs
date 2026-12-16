//! Final attachment check, also compiled by the installed-plugin tests.
//! The trusted slice comes from the checker and catalog, never from
//! parsing English. The submitted records and both SVG styles are
//! untrusted. Exact comparison includes qualifier, projected participants,
//! ordered occurrences, intervening bytes, markup and all attachments.
use roxmltree::{Document, Node};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write};

pub(super) const TEXT: &str = "data-tooltip-text";
pub(super) const BRIEF: &str = "data-tooltip-brief";
pub(super) const IDS: &str = "data-rv-proofs";
pub(super) const PRIVATE: [&str; 8] = [
    "data-rv-claim",
    "data-rv-stmt",
    "data-rv-v2",
    "data-rv-v2-local",
    "data-rv-v2-capture",
    "data-rv-v2-temp",
    "data-rv-v2-call",
    "data-rv-v2-return",
];

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn inactive(s: &str) -> String {
    s.split_whitespace()
        .filter(|s| *s != "tooltip-trigger")
        .collect::<Vec<_>>()
        .join(" ")
}
fn identity(n: Node<'_, '_>) -> Vec<(String, String)> {
    n.attributes()
        .filter(|a| !PRIVATE.contains(&a.name()) && ![TEXT, BRIEF, IDS].contains(&a.name()))
        .map(|a| {
            (
                a.name().to_owned(),
                if a.name() == "class" {
                    inactive(a.value())
                } else {
                    a.value().to_owned()
                },
            )
        })
        .collect()
}

fn check_line(r: &Value, style: &str, range: &str, offset: usize) -> Result<usize, &'static str> {
    let s = r[style].as_str().ok_or("missing text")?;
    let end = offset + s.len();
    if s.trim().is_empty()
        || s.split_whitespace().count() > 25
        || r[range][0] != offset
        || r[range][1] != end
    {
        return Err("bad visible range");
    }
    Ok(end)
}

pub(super) fn audit(
    old: &Document<'_>,
    new: &str,
    approved: &[Value],
    submitted: &[Value],
) -> Result<(), &'static str> {
    if approved != submitted {
        return Err("changed proof record");
    }
    let doc = Document::parse(new).map_err(|_| "invalid V2 XML")?;
    let mut before = old.descendants().filter(|n| n.is_element());
    let mut marks = BTreeMap::<usize, Vec<_>>::new();
    for r in approved {
        marks
            .entry(r["node"].as_u64().ok_or("no node")? as usize)
            .or_default()
            .push(r);
    }
    for (i, n) in doc.descendants().filter(|n| n.is_element()).enumerate() {
        let orig = before.next().ok_or("extra element")?;
        if orig.tag_name() != n.tag_name() || identity(orig) != identity(n) {
            return Err("changed attachment");
        }
        if PRIVATE.iter().any(|a| n.has_attribute(*a)) {
            return Err("private attribute survived");
        }
        let trigger = |n: Node<'_, '_>| {
            n.attribute("class")
                .is_some_and(|c| c.split_whitespace().any(|v| v == "tooltip-trigger"))
        };
        let Some(lines) = marks.remove(&i) else {
            if trigger(n) || [TEXT, BRIEF, IDS].iter().any(|a| n.has_attribute(*a)) {
                return Err("unauthorized tooltip");
            }
            continue;
        };
        if trigger(orig) != trigger(n) {
            return Err("lost tooltip trigger");
        }
        let mut ids = String::new();
        let (mut explain, mut brief) = (String::new(), String::new());
        let head=lines[0];
        if lines.iter().any(|r|!r["scope_anchor"].is_null()) {
            let prefix=head["label"].as_str().ok_or("no arm heading")?;
            if prefix.is_empty() || head["arm"].is_null() || head["cue"].is_null()
                || !head["explain"].as_str().is_some_and(|s|s.starts_with(prefix))
                || !head["brief"].as_str().is_some_and(|s|s.starts_with(prefix))
                || lines.iter().skip(1).any(|r|r["scope_anchor"]!=head["id"]
                    || ["body","arm","cue","label","qualifier"].iter().any(|&k|r[k]!=head[k])) {
                return Err("unproved common arm");
            }
        }
        for r in lines {
            if r["mark"].as_str() != n.attribute("data-rv-id")
                || r["role"].as_str() != n.attribute("data-rv-kind")
            {
                return Err("wrong proof attachment");
            }
            if !ids.is_empty() {
                ids.push(' ');
                explain.push(' ');
                brief.push(' ');
            }
            let (a, b) = (explain.len(), brief.len());
            let z = check_line(r, "explain", "range", a)?;
            let y = check_line(r, "brief", "brief_range", b)?;
            explain.push_str(r["explain"].as_str().unwrap());
            brief.push_str(r["brief"].as_str().unwrap());
            write!(ids, "{}:{a}-{z}:{b}-{y}", r["id"]).unwrap();
        }
        if n.attribute(TEXT) != Some(escape(&explain).as_str())
            || n.attribute(BRIEF) != Some(escape(&brief).as_str())
            || n.attribute(IDS) != Some(ids.as_str())
        {
            return Err("wrong text, range or proof on mark");
        }
    }
    if before.next().is_some() || !marks.is_empty() {
        return Err("missing element");
    }
    Ok(())
}
