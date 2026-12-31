//! Read the installed plugin's public result, including empty pages.
//! These tests use only the two SVGs, public inventory and source.
//! The stricter history-to-geometry comparison runs in the plugin.
use super::rustc::rustc_errors;
use roxmltree::{Document, Node};
use rustviz_lib::{Decision, Function, Notice, Rustviz};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct Report {
    pub bodies: usize,
    pub drawn: usize,
    pub author: usize,
    pub marks: usize,
    pub probes: usize,
    pub gaps: Vec<Gap>,
}

pub struct Gap {
    pub function: String,
    pub name: String,
    // Physical row after which an edit is offered.
    pub row: usize,
    pub full: bool,
}

fn number(el: Node<'_, '_>, key: &str) -> usize {
    el.attribute(key)
        .unwrap_or_else(|| panic!("missing {key} on {:?}", el.tag_name()))
        .parse()
        .unwrap()
}

fn panel<'a>(s: &'a str, kind: &str, height: i32) -> Document<'a> {
    let tree = Document::parse(s).unwrap_or_else(|e| panic!("{kind} is not XML: {e}"));
    let svg = tree.root_element();
    assert!(svg.has_tag_name(("http://www.w3.org/2000/svg", "svg")));
    assert_eq!(svg.attribute("data-rv-panel"), Some(kind));
    assert_eq!(svg.attribute("height").unwrap(), format!("{height}px"));
    let width: i32 = svg
        .attribute("width")
        .unwrap()
        .strip_suffix("px")
        .unwrap()
        .parse()
        .unwrap();
    assert!(width > 0 && height > 0);
    assert_eq!(
        svg.attribute("viewBox").unwrap(),
        format!("0 0 {width} {height}")
    );
    for e in svg.descendants().filter(Node::is_element) {
        assert!(!matches!(
            e.tag_name().name(),
            "script" | "foreignObject" | "a" | "image" | "use"
        ));
        for a in e.attributes() {
            assert!(
                !a.name().starts_with("on") && a.name() != "href",
                "active SVG content"
            );
        }
        for (x, bound) in [("x", width), ("cx", width), ("y", height), ("cy", height)] {
            if let Some(n) = e.attribute(x) {
                let n: i32 = n.parse().unwrap();
                assert!(
                    (0..=bound).contains(&n),
                    "{kind}: {x}={n} outside 0..={bound}"
                );
            }
        }
    }
    tree
}

pub fn normalized(source: &str) -> String {
    source
        .strip_prefix('\u{feff}')
        .unwrap_or(source)
        .replace("\r\n", "\n")
}

fn displayed(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\t' | '\r' => c,
            '\0'..='\u{1f}' => char::from_u32(0x2400 + c as u32).unwrap(),
            '\u{fffe}' | '\u{ffff}' => '\u{fffd}',
            _ => c,
        })
        .collect()
}

// RustViz can remove whole rows at author request. Track physical
// offsets independently, so compiler edits never use the gutter as a
// file coordinate. A gap within a drawn body is anchored at its heading.
struct Source<'a> {
    text: &'a str,
    physical: Vec<usize>,
    visible: Vec<String>,
}

impl<'a> Source<'a> {
    fn read(text: &'a str, code: &Document<'_>) -> Self {
        let mut physical = vec![0];
        physical.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut visible = vec![];
        let mut original = text.split('\n').map(displayed);
        let may_hide = text.contains("rustviz") && text.contains("hide");
        let mut prev = 0;
        for row in code.descendants().filter(|n| n.has_tag_name("text")) {
            let i = visible.len() + 1;
            assert_eq!(number(row, "data-rv-line"), i);
            assert_eq!(row.attribute("data-rv-id").unwrap(), format!("code:L{i}"));
            assert_eq!(row.attribute("data-rv-kind"), Some("code_line"));
            let y = number(row, "y");
            assert!(y > prev);
            prev = y;
            let gutter = row.first_element_child().unwrap();
            assert_eq!(gutter.attribute("class"), Some("line-number"));
            assert_eq!(gutter.text().unwrap().trim(), i.to_string());
            let line: String = gutter
                .next_siblings()
                .skip(1)
                .flat_map(|n| n.descendants())
                .filter(Node::is_text)
                .filter_map(|n| n.text())
                .collect();
            if may_hide {
                assert!(
                    original.any(|s| s == line),
                    "invented visible row {i}: {line:?}"
                );
            } else {
                assert_eq!(original.next().as_ref(), Some(&line), "source row {i}");
            }
            visible.push(line);
        }
        assert!(may_hide || original.next().is_none(), "truncated source");
        Self {
            text,
            physical,
            visible,
        }
    }

    fn file_line(&self, offset: usize) -> usize {
        self.physical.partition_point(|&i| i <= offset)
    }

    fn range(&self, [n, from, to]: [usize; 3]) {
        let text = &self.visible[n - 1];
        assert!(from < to);
        for offset in [from, to] {
            let mut units = 0;
            for c in text.chars() {
                if units >= offset {
                    break;
                }
                units += c.len_utf16();
            }
            assert_eq!(units, offset, "broken source link on line {n}");
        }
    }

    fn token(&self, [n, from, to]: [usize; 3]) -> String {
        let units = self.visible[n - 1]
            .encode_utf16()
            .skip(from)
            .take(to - from)
            .collect::<Vec<_>>();
        String::from_utf16(&units).unwrap()
    }

    fn heading(&self, f: &Function) {
        let h = &f.heading;
        assert!(
            self.text.get(h.start..h.end).is_some(),
            "invalid heading for {f:?}"
        );
        assert_eq!(h.first, self.file_line(h.start));
        assert_eq!(h.last, self.file_line(h.end.saturating_sub(1).max(h.start)));
    }
}

#[derive(serde::Deserialize)]
struct Details {
    pieces: Vec<Vec<[usize; 3]>>,
    items: Vec<Item>,
}

#[derive(serde::Deserialize)]
struct Item {
    text: String,
    pieces: Vec<usize>,
    fact: serde_json::Value,
}

fn caption(mark: Node<'_, '_>, source: &Source<'_>) -> Details {
    let d: Details = serde_json::from_str(mark.attribute("data-rv-details").unwrap()).unwrap();
    assert!(!d.items.is_empty());
    let joined = d
        .items
        .iter()
        .map(|i| i.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(mark.attribute("data-tooltip-text"), Some(joined.as_str()));
    let mut used = BTreeSet::new();
    for item in &d.items {
        assert!(!item.text.is_empty() && item.fact.is_object());
        for &piece in &item.pieces {
            assert!((1..=d.pieces.len()).contains(&piece));
            used.insert(piece);
        }
    }
    assert_eq!(d.pieces.len(), used.len());
    for piece in &d.pieces {
        assert!(!piece.is_empty());
        for &range in piece {
            source.range(range);
        }
    }
    d
}

// Ask about the full Rust program with exactly one use added. A
// leading separator terminates a unit tail if necessary and is an
// empty statement in the other gaps. No probe can affect another.
fn probe(source: &Source<'_>, row: usize, name: &str, mutable: bool, allowed: bool) {
    let mut edit = source.text.to_owned();
    let borrow = if mutable { "&mut " } else { "&" };
    let stmt = format!("; let _ = {borrow}{name};\n");
    let offset = source.physical[row];
    edit.insert_str(offset, &stmt);
    let errors = rustc_errors(&edit).unwrap();
    let context = || format!("after row {row}, {stmt}expected allowed={allowed}, got {errors:?}");
    assert_eq!(errors.is_empty(), allowed, "{}", context());
    for (code, line, _, _) in &errors {
        assert_eq!(line.map(|n| n as usize), Some(row + 1), "{}", context());
        assert!(
            matches!(code.as_deref(), Some("E0381" | "E0382"))
                || mutable && code.as_deref() == Some("E0596"),
            "{}",
            context()
        );
    }
}

fn figure(group: Node<'_, '_>, f: &Function, source: &Source<'_>, oracle: bool, r: &mut Report) {
    let mut headers = BTreeMap::new();
    let mut visible_names = BTreeSet::new();
    let mut winners = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    for mark in group.children().filter(|c| c.has_tag_name("g")) {
        let kind = mark.attribute("data-rv-kind").unwrap();
        let slot = mark.attribute("data-rv-var").unwrap();
        let name = mark.attribute("data-rv-label").unwrap();
        if matches!(kind, "connector" | "temporary") {
            assert!(!mark.has_attribute("data-rv-id") && !mark.has_attribute("data-rv-details"));
            continue;
        }
        assert_eq!(number(mark, "data-rv-body"), f.owner as usize);
        assert!(mark
            .attribute("class")
            .unwrap()
            .split_whitespace()
            .any(|c| c == "tooltip-trigger"));
        assert!(ids.insert(mark.attribute("data-rv-id").unwrap()));
        r.marks += 1;
        let details = caption(mark, source);
        let a = number(mark, "data-rv-line");
        let b = number(mark, "data-rv-line-end");
        assert!(a > 0 && a <= b && b <= source.visible.len());
        match kind {
            "header" => {
                let [token] = details.pieces[0][..] else {
                    panic!("declaration on several rows")
                };
                assert!(headers.insert(slot, (a, name, token)).is_none());
            }
            "arrow" => {
                assert!(mark.has_attribute("data-rv-to"));
                assert!(mark.has_attribute("data-rv-event"));
                assert!(mark.children().any(|n| n.has_tag_name("polygon")));
            }
            "dot" => {
                let triangle = mark
                    .children()
                    .any(|n| n.attribute("class") == Some("notch"));
                assert_eq!(triangle, mark.attribute("data-rv-drop") == Some("true"));
                if triangle {
                    assert!(ends.insert(number(mark, "data-rv-destruction")));
                }
            }
            "fn" => assert!(mark.children().any(|n| n.text() == Some("ƒ"))),
            "line" => {
                let &(heading, label, token) = headers.get(slot).expect("stroke with no binding");
                let spelling = source.token(token);
                assert_eq!(details.pieces[0], [token]);
                let other = match details.pieces.len() {
                    1 => None,
                    2 => {
                        let [by] = details.pieces[1][..] else {
                            panic!("long shadow link")
                        };
                        assert!(token < by);
                        assert!(details.items[0].text.contains("here "));
                        Some(by)
                    }
                    _ => panic!("unexpected gap evidence"),
                };
                assert_eq!(label, name);
                assert!(a < b && a >= heading);
                let (read, exclusive) = match mark.attribute("data-rv-state").unwrap() {
                    "full_privilege" => (true, true),
                    "partial_privilege" => (true, false),
                    "hidden" => {
                        assert!(other.is_some());
                        (false, false)
                    }
                    "full_privilege_uninit" => (false, false),
                    s => panic!("unknown line state {s}"),
                };
                // The gap from visible rows a through b offers insertion
                // before every row in (a,b]. Check every break it spans.
                for visible in a..b {
                    let row = f.heading.first + (visible - heading);
                    let end = source.physical[row];
                    assert_eq!(
                        displayed(&source.text[source.physical[row - 1]..end - 1]),
                        source.visible[visible - 1]
                    );
                    r.gaps.push(Gap {
                        function: f.name.clone(),
                        name: name.to_owned(),
                        row,
                        full: read,
                    });
                    // A numbered heading is a display label. The edit
                    // spells the actual declaration and can test only
                    // the one selected here. Every hidden line must
                    // point to that selected declaration's own line.
                    if let Some(winner) = other {
                        assert!(!read && !exclusive);
                        winners.insert((row, winner));
                        continue;
                    }
                    assert!(visible_names.insert((row, token)));
                    if oracle {
                        probe(source, row, &spelling, false, read);
                        probe(source, row, &spelling, true, exclusive);
                        r.probes += 2;
                    }
                }
            }
            _ => panic!("unrecognized mark {kind}"),
        }
    }
    assert!(
        winners.is_subset(&visible_names),
        "shadow without visible declaration"
    );
}

pub fn verify(src: &str, rv: &Rustviz, oracle: bool) -> Report {
    let normalized = normalized(src);
    let (left, right) = (rv.code_panel_string(), rv.timeline_panel_string());
    let code = panel(&left, "code", rv.height());
    let source = Source::read(&normalized, &code);
    let timeline = panel(&right, "timeline", rv.height());
    let mut r = Report::default();
    let mut ids = BTreeSet::new();
    for n in code.descendants().chain(timeline.descendants()) {
        if let Some(id) = n.attribute("data-rv-id") {
            assert!(!id.is_empty() && ids.insert(id), "duplicate id {id}");
        }
    }
    let mut groups = timeline
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("g"));
    let mut reasons = BTreeMap::<Notice, Vec<String>>::new();
    let mut owners = BTreeSet::new();
    let mut prev = None;
    for f in rv.inventory() {
        source.heading(f);
        assert!(owners.insert(f.owner));
        let order = (f.heading.start, f.owner);
        assert!(prev.is_none_or(|p| p < order));
        prev = Some(order);
        r.bodies += 1;
        let expected = match &f.decision {
            Decision::Inside => {
                let group = groups.next().expect("missing drawn function");
                assert_eq!(number(group, "data-rv-owner"), f.owner as usize);
                figure(group, f, &source, oracle, &mut r);
                r.drawn += 1;
                None
            }
            Decision::Author { .. } => {
                r.author += 1;
                None
            }
            Decision::Crowded {
                transfers, limit, ..
            } => {
                assert!(transfers > limit);
                Some(Notice::Crowded)
            }
            Decision::TooLarge {
                measured, limit, ..
            } => {
                assert!(measured > limit);
                Some(Notice::TooLong)
            }
            Decision::Outside => Some(Notice::Outside),
            Decision::Unchecked => panic!("compiler and source disagree: {f:?}"),
        };
        assert_eq!(f.drawn, matches!(f.decision, Decision::Inside), "{f:?}");
        assert_eq!(f.notice, expected, "{f:?}");
        if let Some(reason) = expected {
            reasons
                .entry(reason)
                .or_default()
                .push(format!("`{}`", f.name));
        }
    }
    assert!(groups.next().is_none(), "extra timeline");
    assert_eq!(ids.len(), source.visible.len() + r.marks);
    assert_eq!(reasons.len(), rv.notes().len());
    for ((kind, names), note) in reasons.into_iter().zip(rv.notes()) {
        let reason = match kind {
            Notice::Outside => "this version only shows simple moves and copies",
            Notice::Crowded => "too much happens on one line",
            Notice::TooLong if names.len() == 1 => "it’s too long",
            Notice::TooLong => "they’re too long",
            Notice::Unchecked => unreachable!(),
        };
        assert_eq!(
            note,
            &format!("Not drawn, because {reason}: {}.", names.join(", "))
        );
    }
    r
}
