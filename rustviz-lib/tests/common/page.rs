//! Read the installed plugin's public result, including empty pages.
//! These tests use only the two SVGs, public inventory and source.
//! The stricter history-to-geometry comparison runs in the plugin.
use super::rustc::diagnostics;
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
    pub exclusive: bool,
    pub shared: bool,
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
    baselines: Vec<usize>,
}

impl<'a> Source<'a> {
    fn read(text: &'a str, code: &Document<'_>) -> Self {
        let mut physical = vec![0];
        physical.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut visible = vec![];
        let mut original = text.split('\n').map(displayed);
        let may_hide = text.contains("rustviz") && text.contains("hide");
        let mut baselines = vec![];
        for row in code.descendants().filter(|n| n.has_tag_name("text")) {
            let i = visible.len() + 1;
            assert_eq!(number(row, "data-rv-line"), i);
            assert_eq!(row.attribute("data-rv-id").unwrap(), format!("code:L{i}"));
            assert_eq!(row.attribute("data-rv-kind"), Some("code_line"));
            let y = number(row, "y");
            assert!(baselines.last().is_none_or(|&prev| y > prev));
            baselines.push(y);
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
            baselines,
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

type Bytes = std::ops::Range<usize>;

impl Source<'_> {
    // The delivered links use visible rows and UTF-16. The compiler
    // reports byte offsets in the physical, edited program.
    fn bytes(&self, shift: usize, [n, a, b]: [usize; 3]) -> Bytes {
        let start = self.physical[shift + n - 1];
        let at = |unit| {
            let mut offset = start;
            let mut count = 0;
            for c in self.text[start..].chars() {
                if count == unit {
                    break;
                }
                count += c.len_utf16();
                offset += c.len_utf8();
            }
            assert_eq!(count, unit);
            offset
        };
        at(a)..at(b)
    }
}

struct Conflict {
    code: &'static str,
    issued: Bytes,
    other_issues: Vec<Bytes>,
    lost: Bytes,
}

struct Question<'a> {
    spelling: &'a str,
    read: bool,
    exclusive: bool,
    fixed: bool,
    through: Option<bool>,
    active: Vec<Bytes>,
    invalid: Option<Conflict>,
}

fn covers(span: &serde_json::Value, at: &Bytes) -> bool {
    let n = |k: &str| span[k].as_u64().unwrap() as usize;
    n("byte_start") <= at.start && n("byte_end") >= at.end
}

// A leading separator finishes a unit tail. Every test gets a fresh
// copy of the complete program. A discarded reference expression
// exercises an actual by-value use, unlike a wildcard assignment.
impl Question<'_> {
    fn check(&self, source: &Source<'_>, row: usize, op: &str) {
        let name = self.spelling;
        let stmt = format!("; {op}{name};\n");
        let pointed = op.ends_with('*');
        let mutable = op.ends_with("&mut ") || op.ends_with("&mut *");
        let allowed = match (pointed, mutable) {
            (true, true) => self.through.expect("write through a pointer"),
            (false, true) => self.exclusive,
            (_, false) => self.read,
        };
        let mut edit = source.text.to_owned();
        let offset = source.physical[row];
        edit.insert_str(offset, &stmt);
        let start = offset + 2 + op.len();
        let inserted = start..start + name.len();
        let errors = diagnostics(&edit).unwrap();
        let context =
            || format!("after row {row}, {stmt}expected allowed={allowed}, got {errors:?}");
        assert_eq!(errors.is_empty(), allowed, "{}", context());
        let mut expired = false;
        let mut loan = false;
        for err in &errors {
            let code = err["code"]["code"].as_str().unwrap_or("");
            let spans = err["spans"].as_array().unwrap();
            let primary = |site: &Bytes| {
                spans
                    .iter()
                    .any(|s| s["is_primary"] == true && covers(s, site))
            };
            let secondary = |site: &Bytes| {
                spans
                    .iter()
                    .any(|s| s["is_primary"] == false && covers(s, site))
            };
            if let Some(c) = self
                .invalid
                .as_ref()
                .filter(|_| matches!(code, "E0505" | "E0506" | "E0597" | "E0502"))
            {
                let later = spans.iter().any(|s| {
                    s["is_primary"] == false
                        && covers(s, &inserted)
                        && s["label"]
                            .as_str()
                            .is_some_and(|label| label.contains("later used"))
                });
                // One read can extend several loans. Every diagnostic
                // must still cite an actual issue required by this
                // reference and the inserted use. Require a witness
                // for the earliest conflict independently.
                let end = code == "E0597";
                let points_to = |at: &Bytes| if end { primary(at) } else { secondary(at) };
                let issued = std::iter::once(&c.issued)
                    .chain(&c.other_issues)
                    .find(|at| points_to(at))
                    .unwrap_or_else(|| panic!("{}", context()));
                assert!(later, "{}", context());
                if c.code == code
                    && points_to(&c.issued)
                    && if end {
                        secondary(&c.lost)
                    } else {
                        primary(&c.lost)
                    }
                {
                    expired = true;
                } else {
                    assert!(
                        spans.iter().any(|s| {
                            let start = s["byte_start"].as_u64().unwrap() as usize;
                            let stop = s["byte_end"].as_u64().unwrap() as usize;
                            s["is_primary"] == !end
                                && issued.end <= start
                                && stop <= offset
                                && s["label"].as_str().is_some_and(|label| match code {
                                    "E0502" => label.contains("mutable borrow"),
                                    "E0505" => label.contains("move out of"),
                                    "E0506" => label.contains("assigned to here"),
                                    _ => label.contains("dropped here"),
                                })
                        }),
                        "{}",
                        context()
                    );
                }
            } else {
                assert!(primary(&inserted), "{}", context());
                match code {
                    "E0381" | "E0382" if !self.read && self.invalid.is_none() => {}
                    "E0596" if mutable && self.fixed && !pointed => {}
                    "E0499" if mutable && self.active.iter().any(secondary) => {
                        loan = true;
                    }
                    "E0502" if (mutable || !self.read) && self.active.iter().any(secondary) => {
                        loan = true;
                    }
                    _ => panic!("{}", context()),
                }
            }
        }
        assert_eq!(expired, self.invalid.is_some(), "{}", context());
        if (mutable && (!self.fixed || pointed) || !self.read) && !self.active.is_empty() {
            assert!(loan, "{}", context());
        }
    }
}

// Recover the chosen input from the public geometry. An unused
// result gets its own track only if no arrow belongs to the call.
fn unused_signs<'a>(group: Node<'a, 'a>, source: &Source<'_>) -> BTreeSet<&'a str> {
    let mut signs = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for sign in group
        .children()
        .filter(|m| m.attribute("data-rv-kind") == Some("fn"))
    {
        let id = sign.attribute("data-rv-var").unwrap();
        *counts.entry(id).or_insert(0usize) += 1;
        let name = sign.attribute("data-rv-label").unwrap();
        let text = format!("The immutable reference that {name} returns isn’t used.");
        if sign.attribute("data-tooltip-text") == Some(&text) {
            assert!(signs.insert(id, sign).is_none());
        }
    }
    let mut endpoints = BTreeMap::new();
    for arrow in group
        .children()
        .filter(|m| m.attribute("data-rv-kind") == Some("arrow"))
    {
        for (port, input) in [("data-rv-to", true), ("data-rv-var", false)] {
            let id = arrow.attribute(port).unwrap();
            if signs.contains_key(id) {
                endpoints
                    .entry(id)
                    .or_insert_with(Vec::new)
                    .push((input, arrow));
            }
        }
    }
    let mut reads = BTreeSet::new();
    for (id, sign) in signs {
        let hit = sign.first_element_child().unwrap();
        let x = number(hit, "x") + 10;
        let y = number(hit, "y") + 13;
        let d = caption(sign, source);
        let mut incoming = BTreeMap::new();
        let mut ends = BTreeMap::new();
        for (input, arrow) in endpoints.remove(id).unwrap_or_default() {
            let mut points = arrow
                .first_element_child()
                .unwrap()
                .attribute("points")
                .unwrap()
                .split_whitespace();
            let pt = if input {
                points.next_back()
            } else {
                points.next()
            }
            .unwrap();
            let (u, v) = pt.split_once(',').unwrap();
            let at = (u.parse::<usize>().unwrap(), v.parse::<usize>().unwrap());
            // Disjoint arrows can share a height. Order the
            // operands by their own facts and check both axes.
            let fact = &caption(arrow, source).items[0].fact;
            if input {
                let k = fact["Event"]
                    .as_u64()
                    .or_else(|| fact["Direct"][0].as_u64())
                    .unwrap();
                assert!(incoming.insert(k, (at, arrow)).is_none());
            } else {
                assert_eq!(arrow.attribute("data-rv-event"), Some("end_borrow"));
                assert!(ends.insert(fact["Release"].as_u64().unwrap(), at).is_none());
            }
        }
        assert_eq!(counts[id], (incoming.len() + ends.len()).max(1));
        if let Some((_, &((u, v), arrow))) = incoming.last_key_value() {
            assert_eq!((x.abs_diff(u), y), (10, v));
            if arrow.attribute("data-rv-var").unwrap().starts_with('v')
                && matches!(
                    arrow.attribute("data-rv-event"),
                    Some("copy" | "slice" | "move")
                )
            {
                let input = caption(arrow, source);
                assert_eq!(input.pieces[1], d.pieces[0]);
                reads.insert(arrow.attribute("data-rv-id").unwrap());
            }
        } else if let Some((_, &(u, v))) = ends.first_key_value() {
            assert_eq!((x.abs_diff(u), y), (10, v));
        } else {
            assert!(d.items[0].fact["Event"].is_number());
            continue;
        }
        assert!(d.items[0].fact["Function"].is_number());
    }
    reads
}

fn figure(group: Node<'_, '_>, f: &Function, source: &Source<'_>, oracle: bool, r: &mut Report) {
    // The diagram paints lines first. Recover possible issues for
    // the subject of each line independently of the text on it.
    let mut issues: BTreeMap<_, Vec<[usize; 3]>> = BTreeMap::new();
    for mark in group
        .children()
        .filter(|n| n.attribute("data-rv-event") == Some("borrow"))
    {
        let from = mark.attribute("data-rv-var").unwrap();
        let evidence = caption(mark, source);
        issues.entry(from).or_default().push(evidence.pieces[0][0]);
    }
    // Match the origin link on a reference stroke to the arrow
    // that delivered the result, including when a later name is a copy.
    let mut string_inputs = BTreeSet::new();
    let mut slices = BTreeSet::new();
    let mut labels = BTreeSet::new();
    for mark in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("header"))
    {
        let name = mark.attribute("data-rv-label").unwrap();
        let slot = mark.attribute("data-rv-var").unwrap();
        labels.insert(name.trim_start_matches("r#"));
        let d = caption(mark, source);
        if d.items[0].text.starts_with(&format!("{name}: &String,")) {
            string_inputs.insert(slot);
        } else if d.items[0].text.starts_with(&format!("{name}: &str,")) {
            slices.insert(slot);
        }
    }
    let mut results = BTreeMap::new();
    let mut via_string = BTreeSet::new();
    // A call has the same label at every endpoint. It cannot have
    // the label of a variable in this function, even in its own let.
    let mut calls = BTreeMap::new();
    for mark in group.children().filter(|n| n.has_attribute("data-rv-id")) {
        for (end, label) in [
            ("data-rv-var", "data-rv-label"),
            ("data-rv-to", "data-rv-to-label"),
        ] {
            if let Some(id) = mark.attribute(end).filter(|id| id.starts_with('f')) {
                let name = mark.attribute(label).unwrap();
                assert!(!labels.contains(name.trim_start_matches("r#")), "{name}");
                assert_eq!(*calls.entry(id).or_insert(name), name);
            }
        }
    }
    let unused = unused_signs(group, source);
    for mark in group.children().filter(|n| {
        matches!(
            n.attribute("data-rv-event"),
            Some("copy" | "slice" | "move")
        )
    }) {
        let d = caption(mark, source);
        let to = mark.attribute("data-rv-to-label").unwrap();
        let call = mark.attribute("data-rv-label").unwrap();
        let slot = mark.attribute("data-rv-to").unwrap();
        let direct = format!("{to} is assigned the immutable reference that {call} returns.");
        let converted = format!("{call} returns an immutable reference to a String. {to} is assigned a slice of that String.");
        let mut text = d.items[0].text.as_str();
        let suffix = " The reference it returns isn’t used.";
        if unused.contains(mark.attribute("data-rv-id").unwrap()) {
            text = text
                .strip_suffix(suffix)
                .expect("unused result on the argument");
            match mark.attribute("data-rv-event").unwrap() {
                "copy" => assert_eq!(text, format!("{call} is copied into {to}.")),
                "move" => assert_eq!(text, format!("{call} moves into {to}.")),
                _ => {}
            }
        } else {
            assert!(!text.ends_with(suffix));
        }
        if mark.attribute("data-rv-event") == Some("move") {
            continue;
        }
        let sliced = mark.attribute("data-rv-event") == Some("slice");
        let returned = format!("{call} returns an immutable reference to a String. The caller receives a slice of that String.");
        let target = if slot == "caller" {
            "to the caller".to_owned()
        } else {
            format!("into {to}")
        };
        let read = format!("A slice of the String that {call} refers to goes {target}.");
        assert_eq!(
            sliced,
            text.starts_with(&converted) || text == read || text == returned
        );
        if text == returned {
            assert_eq!(slot, "caller");
        }
        if text == read {
            let input = mark.attribute("data-rv-var").unwrap();
            assert!(string_inputs.contains(input));
            assert!(slot == "caller" || slot.starts_with('f') || slices.contains(slot));
        }
        let through = text
            .strip_prefix(&format!("{to} is assigned a slice of the String that "))
            .and_then(|s| s.split_once(" refers to."));
        if let Some((receiver, _)) = through {
            assert!(matches!(
                call.strip_suffix("()").unwrap_or(call).rsplit("::").next(),
                Some("as_str" | "r#as_str")
            ));
            assert!(slices.contains(slot));
            assert_eq!(d.pieces.len(), 3);
            assert!(group.children().any(|arrow| {
                arrow.attribute("data-rv-event") == Some("copy")
                    && string_inputs.contains(arrow.attribute("data-rv-var").unwrap())
                    && arrow.attribute("data-rv-label") == Some(receiver)
                    && arrow.attribute("data-rv-to-label") == Some(call)
                    && arrow.attribute("data-rv-to") == mark.attribute("data-rv-var")
                    && caption(arrow, source).pieces.get(1) == Some(&d.pieces[0])
            }));
        }
        if let Some(tail) = text
            .strip_prefix(&direct)
            .or_else(|| text.strip_prefix(&converted))
            .or_else(|| through.map(|(_, tail)| tail))
        {
            if text.starts_with(&converted) {
                assert!(slices.contains(slot));
                via_string.insert(d.pieces[0].clone());
            } else if string_inputs.contains(slot) {
                via_string.insert(d.pieces[0].clone());
            }
            let kept = if tail.is_empty() {
                None
            } else {
                Some(
                    tail.strip_prefix(&format!(" By {call}’s signature, using {to} keeps "))
                        .and_then(|s| s.strip_suffix(" borrowed."))
                        .unwrap()
                        .to_owned(),
                )
            };
            assert!(results.insert(d.pieces[0].clone(), (call, kept)).is_none());
        } else if let Some(owner) = d.items[0]
            .text
            .strip_prefix(&format!("{to} is assigned an immutable reference into "))
            .and_then(|s| s.strip_suffix('.'))
        {
            assert!(matches!(
                call.strip_suffix("()").unwrap_or(call).rsplit("::").next(),
                Some("as_str" | "r#as_str")
            ));
            assert_eq!(d.pieces.len(), 3);
            assert!(group.children().any(|arrow| {
                arrow.attribute("data-rv-event") == Some("borrow")
                    && arrow.attribute("data-rv-label") == Some(owner)
                    && arrow.attribute("data-rv-to-label") == Some(call)
                    && arrow.attribute("data-rv-to") == mark.attribute("data-rv-var")
                    && caption(arrow, source).pieces.get(1) == Some(&d.pieces[0])
            }));
            assert!(results
                .insert(d.pieces[0].clone(), (call, Some(owner.to_owned())))
                .is_none());
        }
    }
    let mut headers = BTreeMap::new();
    let mut visible_names = BTreeSet::new();
    let mut winners = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    let mut forks = BTreeMap::<(&str, usize), Vec<u64>>::new();
    let mut paths = BTreeMap::new();
    let mask = |node: Node<'_, '_>, key: &str| {
        let set = u64::from_str_radix(node.attribute(key).unwrap(), 16).unwrap();
        assert_ne!(set, 0);
        set
    };
    for mark in group.children().filter(|c| c.has_tag_name("g")) {
        let kind = mark.attribute("data-rv-kind").unwrap();
        let (slot, name) = if mark.attribute("data-rv-control") == Some("true") {
            assert!(matches!(kind, "leg" | "rail" | "fork"));
            ("control", "")
        } else {
            (
                mark.attribute("data-rv-var").unwrap(),
                mark.attribute("data-rv-label").unwrap(),
            )
        };
        if kind == "fork" {
            let site = number(mark, "data-rv-choice");
            let circles: Vec<_> = mark.children().filter(Node::is_element).collect();
            assert_eq!(circles.len(), 2);
            assert!(circles.iter().all(|n| n.has_tag_name("circle")));
            assert_eq!(number(circles[0], "cx"), number(circles[1], "cx"));
            assert!(number(circles[0], "cy") < number(circles[1], "cy"));
            let arms = forks.remove(&(slot, site)).expect("rings without legs");
            let mut union = 0;
            for &w in &arms {
                assert_eq!(union & w, 0);
                union |= w;
            }
            assert_eq!(union, mask(mark, "data-rv-ways"));
            assert_eq!(paths.entry(site).or_insert_with(|| arms.clone()), &arms);
        }
        if matches!(kind, "connector" | "temporary" | "fork") {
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
            "leg" | "rail" => {
                let site = number(mark, "data-rv-choice");
                assert_eq!(details.items.len(), 1);
                assert_eq!(details.items[0].fact["Way"][0], site);
                let ways = mask(mark, "data-rv-ways");
                if kind == "leg" {
                    let list = forks.entry((slot, site)).or_insert_with(Vec::<u64>::new);
                    assert_eq!(details.items[0].fact["Way"][1], list.len());
                    list.push(ways);
                }
            }
            "header" => {
                let [token] = details.pieces[0][..] else {
                    panic!("declaration on several rows")
                };
                let reference = details.items[0].text.starts_with(&format!("{name}: &"));
                let pointer = details.items[0].text.starts_with(&format!("{name}: &mut "));
                let fixed = details.items.len() == 2;
                assert!(headers
                    .insert(slot, (a, name, token, reference, pointer, fixed))
                    .is_none());
            }
            "arrow" => {
                assert!(mark.has_attribute("data-rv-to"));
                assert!(mark.has_attribute("data-rv-event"));
                assert!(mark.children().any(|n| n.has_tag_name("polygon")));
            }
            "dot" => {
                // Independently read the nearest printed line. Use the
                // actual baseline, without trusting the track metadata.
                let y = number(mark.first_element_child().unwrap(), "cy");
                let d = y.abs_diff(source.baselines[a - 1]);
                if a > 1 {
                    assert!(d < y.abs_diff(source.baselines[a - 2]));
                }
                if let Some(&next) = source.baselines.get(a) {
                    assert!(d < y.abs_diff(next));
                }
                let triangle = mark
                    .children()
                    .any(|n| n.attribute("class") == Some("notch"));
                assert_eq!(triangle, mark.attribute("data-rv-drop") == Some("true"));
                let hollow = mark
                    .children()
                    .any(|n| n.attribute("class") == Some("possible"));
                assert_eq!(hollow, mark.attribute("data-rv-drop") == Some("may"));
                if mark.has_attribute("data-rv-ways") {
                    assert_eq!(triangle || hollow, mark.has_attribute("data-rv-drop-ways"));
                    if triangle || hollow {
                        let support = mask(mark, "data-rv-ways");
                        let drops = mask(mark, "data-rv-drop-ways");
                        assert_eq!(drops & support, drops);
                        assert_eq!(drops == support, triangle);
                        if hollow {
                            assert!(mark.attribute("data-tooltip-text").unwrap().contains("If "));
                        }
                    }
                } else if triangle {
                    assert!(ends.insert(number(mark, "data-rv-destruction")));
                } else {
                    assert!(!hollow);
                }
            }
            "fn" => assert!(mark.children().any(|n| n.text() == Some("ƒ"))),
            "build" => {
                let digits = name.strip_prefix('◇').unwrap();
                assert!(digits.parse::<usize>().unwrap() > 0);
                assert!(mark
                    .children()
                    .any(|n| n.has_tag_name("text") && n.text() == Some(digits)));
                assert!(mark.children().any(|n| n.has_tag_name("polygon")));
                let hit = mark.first_element_child().unwrap();
                assert!(hit.has_tag_name("rect"));
                let y = number(hit, "y") + number(hit, "height") / 2;
                let nearest = y.abs_diff(source.baselines[a - 1]);
                assert!(source
                    .baselines
                    .iter()
                    .enumerate()
                    .all(|(i, z)| i + 1 == a || y.abs_diff(*z) > nearest));
            }
            "line" => {
                let &(heading, label, token, reference, pointer, fixed) =
                    headers.get(slot).expect("stroke with no binding");
                let spelling = source.token(token);
                assert_eq!(details.pieces[0], [token]);
                let sentence = &details.items[0].text;
                let other = if sentence.contains(" here ") && sentence.contains(" means ") {
                    let [by] = details.pieces[1][..] else {
                        panic!("long shadow link")
                    };
                    assert!(token < by);
                    Some(by)
                } else {
                    None
                };
                let shift = f.heading.first - heading;
                let mut active = vec![];
                let mut invalid = None;
                let active_mut = sentence.contains(" is borrowed mutably by ");
                if sentence.contains(" is borrowed immutably by ")
                    || sentence.contains(" has reserved a mutable borrow of ")
                    || active_mut
                {
                    assert!(details.pieces.len() >= 2);
                    active = issues[slot]
                        .iter()
                        .map(|&p| source.bytes(shift, p))
                        .collect();
                    assert!(!active.is_empty());
                } else if reference && sentence.contains(", so you can’t use ") {
                    let code = if sentence.contains(" moved on L") {
                        "E0505"
                    } else if sentence.contains(" was reassigned on L") {
                        "E0506"
                    } else if sentence.contains(" was borrowed mutably on L")
                        || sentence.contains(" mutably once its arguments were ready, on L")
                    {
                        "E0502"
                    } else {
                        assert!(sentence.contains(" went out of scope on L"));
                        "E0597"
                    };
                    let prefix = 1 + usize::from(other.is_some());
                    let [before @ .., _owner, issue, loss] = &details.pieces[prefix..] else {
                        panic!("no conflict")
                    };
                    let mut other_issues = vec![];
                    let suffix = if fixed { "" } else { "’s old value" };
                    let (_, denial) = sentence.split_once(", so you can’t use ").unwrap();
                    let (object, _) = denial.split_once([',', '.']).unwrap();
                    assert_eq!(object, format!("{name}{suffix}"));
                    if let Some((prefix, tail)) =
                        sentence.split_once(" mutably once its arguments were ready, on L")
                    {
                        let (method, _) = prefix.split_once(" borrowed ").unwrap();
                        let (line, _) = tail.split_once(',').unwrap();
                        let line: usize = line.parse().unwrap();
                        let [token] = loss[..] else {
                            panic!("activation without a method")
                        };
                        assert!(token[0] < line && line <= a);
                        assert_eq!(
                            method.strip_suffix("()").unwrap_or(method),
                            source.token(token)
                        );
                    }
                    if code == "E0506" {
                        // A replacement is drawn at delivery. The compiler points
                        // at the identifier being reassigned, even on another row.
                        let [left] = loss[..] else {
                            panic!("replacement without one target")
                        };
                        assert!(sentence.contains(&format!(" was reassigned on L{},", left[0])));
                    }
                    if let Some((via, rest)) = before.split_first() {
                        let (call, kept) = &results[via];
                        let owners = kept.as_deref().expect("a result loss needs an owner");
                        let what = if fixed { name } else { "that value" };
                        assert!(sentence.ends_with(&format!(
                            " By {call}’s signature, using {what} would keep {owners} borrowed."
                        )));
                        for evidence in rest {
                            let [at] = evidence[..] else {
                                panic!("expected an issue token")
                            };
                            assert!(issues.values().any(|arrows| arrows.contains(&at)));
                            other_issues.push(source.bytes(shift, at));
                        }
                    } else {
                        assert!(!sentence.contains(" would keep "));
                    }
                    assert!(issues.values().any(|arrows| arrows.contains(&issue[0])));
                    invalid = Some(Conflict {
                        code,
                        issued: source.bytes(shift, issue[0]),
                        other_issues,
                        lost: source.bytes(shift, loss[0]),
                    });
                } else if reference
                    && (sentence.contains(" holds the immutable reference returned by ")
                        || sentence.contains(" holds a slice of the String that "))
                {
                    let [_, origin] = details.pieces.as_slice() else {
                        panic!("reference without call")
                    };
                    let call = results[origin].0;
                    let expected = if slices.contains(slot) && via_string.contains(origin) {
                        format!(
                            "{name} holds a slice of the String that {call}’s result refers to."
                        )
                    } else {
                        format!("{name} holds the immutable reference returned by {call}.")
                    };
                    assert_eq!(sentence, &expected);
                } else if reference && sentence.contains(" is an immutable reference into ") {
                    assert!(slices.contains(slot));
                    assert_eq!(details.pieces.len(), 2);
                } else if pointer && sentence.contains(" is a mutable reference to ") {
                    assert_eq!(details.pieces.len(), 1); // a parameter links to itself
                    assert!(sentence.ends_with(&format!("You can read or write through {label}.")));
                } else if mark.has_attribute("data-rv-ways") && sentence.contains("moved on L") {
                    assert!(details.pieces.len() >= 2);
                    let mut latest = 0;
                    for ranges in &details.pieces[1..] {
                        let [site] = ranges[..] else {
                            panic!("multiline loss")
                        };
                        assert_eq!(
                            source.token(site).trim_start_matches("r#"),
                            spelling.trim_start_matches("r#")
                        );
                        assert!(site[0] >= latest && site[0] <= a);
                        latest = site[0];
                    }
                    assert!(sentence.contains(&format!("L{latest}")));
                    assert_eq!(
                        mark.attribute("data-rv-state"),
                        Some("full_privilege_uninit")
                    );
                } else if reference && sentence.contains(" is an immutable reference to ") {
                    assert!(matches!(details.pieces.len(), 1 | 2));
                } else {
                    assert_eq!(details.pieces.len(), 1 + usize::from(other.is_some()));
                }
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
                if !active.is_empty() && other.is_none() {
                    assert_eq!(read, !active_mut);
                    assert!(!exclusive);
                }
                if invalid.is_some() {
                    assert!(!read && !exclusive);
                }
                let question = Question {
                    spelling: &spelling,
                    read,
                    exclusive,
                    fixed,
                    through: pointer.then_some(
                        sentence.ends_with(&format!("You can read or write through {label}.")),
                    ),
                    active,
                    invalid,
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
                        exclusive,
                        shared: !question.active.is_empty(),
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
                        question.check(source, row, "let _ = &");
                        question.check(source, row, "let _ = &mut ");
                        r.probes += 2;
                        if pointer {
                            question.check(source, row, "let _ = &*");
                            question.check(source, row, "let _ = &mut *");
                            r.probes += 2;
                        } else if reference {
                            question.check(source, row, "");
                            r.probes += 1;
                        }
                    }
                }
            }
            _ => panic!("unrecognized mark {kind}"),
        }
    }
    assert!(forks.is_empty());
    assert!(paths.values().all(|v| v.len() >= 2));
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
            Decision::Outside => match f.notice {
                Some(Notice::If) => {
                    assert!(normalized[f.heading.end..].contains("if"));
                    Some(Notice::If)
                }
                Some(Notice::Match) => {
                    assert!(normalized[f.heading.end..].contains("match"));
                    Some(Notice::Match)
                }
                Some(Notice::BlockAssignment) => {
                    assert!(normalized[f.heading.end..].contains('='));
                    Some(Notice::BlockAssignment)
                }
                Some(Notice::MutableReceiver | Notice::Receiver) => {
                    assert!(normalized[..f.heading.start].contains("impl"));
                    assert!(normalized[f.heading.start..f.heading.end].contains("self"));
                    if f.notice == Some(Notice::MutableReceiver) {
                        Some(Notice::MutableReceiver)
                    } else {
                        Some(Notice::Receiver)
                    }
                }
                Some(Notice::Impl) => {
                    assert!(normalized[..f.heading.start].contains("impl"));
                    Some(Notice::Impl)
                }
                _ => Some(Notice::Outside),
            },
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
            Notice::Outside => "this version only shows simple moves, copies and borrows",
            Notice::If if names.len() == 1 => "it has an `if`",
            Notice::If => "each has an `if`",
            Notice::Match if names.len() == 1 => "it has a `match`",
            Notice::Match => "each has a `match`",
            Notice::BlockAssignment => "an assignment has a block on the right",
            Notice::Impl if names.len() == 1 => "it belongs to a trait implementation",
            Notice::Impl => "each belongs to a trait implementation",
            Notice::MutableReceiver if names.len() == 1 => "it takes `self` by mutable reference",
            Notice::MutableReceiver => "each takes `self` by mutable reference",
            Notice::Receiver => "this version needs a shared receiver like `&self`",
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
