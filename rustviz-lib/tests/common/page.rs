//! Read the installed plugin's public result, including empty pages.
//! These tests use only the two SVGs, public inventory and source.
//! The stricter history-to-geometry comparison runs in the plugin.
mod dates;
mod positions;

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
    // On this physical row at the indicated byte, or just after
    // the row when the line offers a line-start edit.
    pub row: usize,
    pub inline: Option<usize>,
    pub full: bool,
    pub exclusive: bool,
    pub may_be_empty: bool,
    pub borrowed_mutably: bool,
    pub borrowed_immutably: bool,
}

fn number(el: Node<'_, '_>, key: &str) -> usize {
    el.attribute(key)
        .unwrap_or_else(|| panic!("missing {key} on {:?}", el.tag_name()))
        .parse()
        .unwrap()
}

fn track<'a>(el: Node<'a, '_>) -> impl Iterator<Item = usize> + 'a {
    el.attribute("points")
        .unwrap()
        .split_whitespace()
        .map(|xy| xy.split_once(',').unwrap().1.parse().unwrap())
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
        // These measurements assume panel coordinates. Only the
        // arrowhead has a local origin, checked against the shaft.
        if e.has_attribute("transform") {
            assert!(e.has_tag_name("polygon") && e.attribute("class") == Some("arrow-head"));
        }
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

#[derive(Default)]
struct Comments {
    directives: BTreeMap<usize, usize>,
    whole: BTreeSet<usize>,
    beside: BTreeSet<usize>,
}

// Put a fresh identifier just before every possible directive or
// ordinary line comment in a test copy. It becomes an identifier token precisely outside
// strings, block comments and earlier line comments. Preserve
// line numbers so the probe below can still edit the full file.
fn comments(text: &str) -> Comments {
    use proc_macro2::{TokenStream, TokenTree};
    let mut result = Comments::default();
    if !text.contains("rustviz") {
        return result;
    }
    let mut prefix = String::from("__rv_directive");
    while text.contains(&prefix) {
        prefix.push('_');
    }
    let mut tagged = String::new();
    let mut tags = BTreeMap::new();
    for (n, line) in text.split('\n').enumerate() {
        let mut cursor = 0;
        if n == 0 && line.starts_with("#!") && !line[2..].trim_start().starts_with('[') {
            tagged.push('\n');
            continue;
        }
        for (i, _) in line.match_indices("//") {
            let tail = &line[i + 2..];
            let directive = tail
                .split_once(':')
                .is_some_and(|(a, _)| a.trim() == "rustviz");
            if tail.starts_with('!') || tail.starts_with('/') && !tail.starts_with("//") {
                continue;
            }
            let whole = line[..i]
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, '\u{200e}' | '\u{200f}'));
            let name = format!("{prefix}{}", tags.len());
            tags.insert(name.clone(), (n + 1, i, directive, whole));
            tagged.push_str(&line[cursor..i]);
            tagged.push_str(&format!(" {name} "));
            cursor = i;
        }
        tagged.push_str(&line[cursor..]);
        tagged.push('\n');
    }
    if !tags.is_empty() {
        let mut pending = vec![tagged.parse::<TokenStream>().expect("tokenize fixture")];
        while let Some(group) = pending.pop() {
            for token in group {
                match token {
                    TokenTree::Group(g) => pending.push(g.stream()),
                    TokenTree::Ident(id) => {
                        if let Some(&(n, i, directive, whole)) = tags.get(&id.to_string()) {
                            if directive {
                                assert!(result.directives.insert(n, i).is_none());
                            }
                            if whole {
                                assert!(result.whole.insert(n));
                            } else if !directive {
                                assert!(result.beside.insert(n));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    result
}

// Use the original syntax, independently of the plugin's line map.
// Account for each requested root function and its ordinary comments.
fn hidden_rows<'a>(
    text: &'a str,
    comments: &Comments,
    inventory: &[Function],
) -> BTreeMap<usize, Option<&'a str>> {
    use syn::spanned::Spanned;
    let mut expected = BTreeMap::new();
    for f in inventory {
        if let Decision::Author { hidden: true, line } = f.decision {
            assert!(expected.insert(line, &f.heading).is_none());
        }
    }
    let mut hidden = BTreeMap::new();
    if expected.is_empty() {
        return hidden;
    }
    let lines: Vec<_> = text.split('\n').collect();
    let file = syn::parse_file(text).expect("read hidden functions");
    let start = file.shebang.as_deref().map_or(0, str::len);
    for item in file.items {
        let syn::Item::Fn(f) = item else { continue };
        let line = f.span().start().line;
        let Some(heading) = expected.remove(&line) else {
            continue;
        };
        // Raw identifiers and Unicode names need not print as written.
        assert_eq!(heading.first, line);
        assert_eq!(heading.start, start + f.span().byte_range().start);
        assert!(f.attrs.is_empty() && f.sig.constness.is_none() && f.sig.asyncness.is_none());
        let comment = &lines[line - 1][comments.directives[&line]..];
        assert_eq!(
            comment.split_once(':').unwrap().1.split_whitespace().next(),
            Some("hide")
        );
        let last = f.block.brace_token.span.close().end().line;
        let mut first = line;
        while comments.whole.contains(&(first - 1)) {
            first -= 1;
        }
        assert!(first == line || !comments.beside.contains(&(first - 1)));
        let id = f.sig.ident.span().byte_range();
        let name = &text[start + id.start..start + id.end];
        for row in first..=last {
            assert!(hidden.insert(row, (row == line).then_some(name)).is_none());
        }
    }
    assert!(expected.is_empty(), "missing helper {expected:?}");
    hidden
}

fn covers(span: &serde_json::Value, at: &Bytes) -> bool {
    let n = |k: &str| span[k].as_u64().unwrap() as usize;
    n("byte_start") <= at.start && n("byte_end") >= at.end
}

// Check every row, including blank rows and functions without a
// drawing. A compiler edit keeps the original directive comment.
struct Source<'a> {
    text: &'a str,
    physical: Vec<usize>,
    visible: Vec<String>,
    tracks: BTreeMap<usize, std::ops::RangeInclusive<usize>>,
    ends: std::cell::OnceCell<(usize, dates::Ends)>,
}

impl<'a> Source<'a> {
    fn read(text: &'a str, code: &Document<'_>, inventory: &[Function]) -> Self {
        let mut physical = vec![0];
        physical.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut visible = vec![];
        let comments = comments(text);
        let hidden = hidden_rows(text, &comments, inventory);
        let mut printed = code.descendants().filter(|n| n.has_tag_name("text"));
        let mut tracks = BTreeMap::new();
        let mut previous: Option<(usize, usize)> = None;
        let mut place = |row: Node<'_, '_>| {
            let y = number(row, "y");
            let spread = row
                .attribute("data-rv-spread")
                .map_or(0, |_| number(row, "data-rv-spread"));
            let top = y - 5 - spread / 2;
            // Every point of the interval must be nearer this
            // printed baseline, even if its declared spread is wrong.
            if let Some((above, bottom)) = previous {
                assert!(above < y && bottom < top);
                assert!(top.abs_diff(y) < top.abs_diff(above));
                assert!(bottom.abs_diff(above) < bottom.abs_diff(y));
            }
            previous = Some((y, top + spread));
            top..=top + spread
        };
        let mut first = 0;
        let mut names = Vec::new();
        for (index, raw) in text.split('\n').enumerate() {
            let i = index + 1;
            if let Some(name) = hidden.get(&i) {
                visible.push(String::new());
                if !hidden.contains_key(&(i - 1)) {
                    first = i;
                    names.clear();
                }
                if let Some(name) = name {
                    names.push(format!("`{name}`"));
                }
                if !hidden.contains_key(&(i + 1)) {
                    let marker = printed.next().expect("missing omission");
                    assert_eq!(marker.attribute("data-rv-kind"), Some("omission"));
                    assert!(
                        !marker.has_attribute("data-rv-line")
                            && !marker.has_attribute("data-rv-id")
                    );
                    assert_eq!(marker.attribute("style"), Some("fill:var(--rv-comment)"));
                    let range = if first == i {
                        format!("Line {first}")
                    } else {
                        format!("Lines {first} to {i}")
                    };
                    let message = format!("{range} not shown: {}.", names.join(", "));
                    let actual: String = marker
                        .descendants()
                        .filter(Node::is_text)
                        .filter_map(|n| n.text())
                        .collect();
                    assert_eq!(actual, message);
                    assert_eq!(place(marker).count(), 1);
                }
                continue;
            }
            let row = printed.next().expect("missing source row");
            assert_eq!(number(row, "data-rv-line"), i);
            assert_eq!(row.attribute("data-rv-id").unwrap(), format!("code:L{i}"));
            assert_eq!(row.attribute("data-rv-kind"), Some("code_line"));
            tracks.insert(i, place(row));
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
            let prefix = comments.directives.get(&i).map_or(raw, |&end| &raw[..end]);
            assert_eq!(line, displayed(prefix), "source row {i}");
            visible.push(line);
        }
        assert!(printed.next().is_none(), "extra source row");
        Self {
            text,
            physical,
            visible,
            tracks,
            ends: Default::default(),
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

    fn title(&self, f: &Function, all: &[Function]) -> String {
        let same = || all.iter().filter(|other| other.name == f.name);
        let row = f.heading.first;
        if same().nth(1).is_none() {
            return f.name.clone();
        }
        if same()
            .filter(|other| other.heading.first == f.heading.first)
            .nth(1)
            .is_none()
        {
            return format!("{} (L{row})", f.name);
        }
        let prefix = &self.text[self.physical[f.heading.first - 1]..f.heading.start];
        format!(
            "{} (L{row}, C{})",
            f.name,
            1 + prefix.encode_utf16().count()
        )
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

fn mask(node: Node<'_, '_>, key: &str) -> u64 {
    let set = u64::from_str_radix(node.attribute(key).unwrap(), 16).unwrap();
    assert_ne!(set, 0);
    set
}

// No two different claims can answer for the same arrival.
// On the remaining arrivals a conditional explanation may
// leave an ordinary possession implicit.
fn explanations(mark: Node<'_, '_>, messages: &[Item]) {
    let mut available = mask(mark, "data-rv-ways");
    assert!(!messages.is_empty());
    for message in messages {
        let claim = &message.fact["Along"];
        let support = claim[1].as_u64().unwrap();
        assert_ne!(support, 0);
        assert_eq!(support & available, support);
        available ^= support;
        assert!(!message.text.contains("you can") && !message.text.contains("You can"));
    }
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
    // Convert UTF-16 columns on the page to byte spans for rustc.
    fn bytes(&self, [n, a, b]: [usize; 3]) -> Bytes {
        let start = self.physical[n - 1];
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

mod loans;
mod releases;

// A tested temporary has either a split with two private drops
// or no rings and a common drop. In both cases the subject starts
// between the start of the choice and the callee token. Grouping
// can make the start of the subject earlier than the callee.
#[derive(Default)]
struct Tested {
    start: usize,
    split: bool,
    receipt: Option<(usize, u64, usize)>,
    ring: Option<(usize, u64, usize)>,
    endings: BTreeMap<Option<usize>, (usize, u64, usize)>,
}

impl Tested {
    fn dot(&mut self, fact: &serde_json::Value, ways: u64, y: usize, drop: bool) {
        if drop {
            let site = fact["TestEnd"][0].as_u64().unwrap() as usize;
            let leg = fact["TestEnd"][1].as_u64().map(|i| i as usize);
            assert_eq!(self.split, leg.is_some());
            assert!(self.endings.insert(leg, (site, ways, y)).is_none());
        } else {
            let site = fact["At"].as_u64().unwrap() as usize;
            assert!(self.receipt.replace((site, ways, y)).is_none());
        }
    }

    fn verify(self, bounds: &BTreeMap<usize, (usize, usize)>, paths: &BTreeMap<usize, Vec<u64>>) {
        let (call, ways, receipt) = self.receipt.unwrap();
        let mut matches = bounds.range(self.start..=call);
        let (&choice, &(top, bottom)) = matches.next().unwrap();
        assert!(matches.next().is_none() && receipt < top);
        let arms = &paths[&choice];
        assert_eq!(ways, arms.iter().fold(0, |set, arm| set | arm));
        if self.split {
            assert_eq!(self.ring, Some((choice, ways, top)));
            assert_eq!(arms.len(), 2);
            assert_eq!(self.endings.len(), 2);
            for (i, &leg) in arms.iter().enumerate() {
                let (path, visits, y) = self.endings[&Some(i)];
                assert_eq!((path, visits), (call, leg));
                assert!(top < y && y < bottom);
            }
        } else {
            assert!(self.ring.is_none());
            assert_eq!(self.endings.len(), 1);
            let (path, visits, y) = self.endings[&None];
            assert_eq!((path, visits), (call, ways));
            assert!(bottom < y);
        }
    }
}

fn figure(group: Node<'_, '_>, f: &Function, source: &Source<'_>, oracle: bool, r: &mut Report) {
    releases::check(group, source);
    // The diagram paints lines first. Recover possible issues for
    // the subject of each line independently of the text on it.
    let mut issues: BTreeMap<_, Vec<[usize; 3]>> = BTreeMap::new();
    let mut exclusive_issues = BTreeSet::new();
    // Each receipt has one supplier per visit. There can be
    // several at a written break, including indirect suppliers.
    let visits = |node: Node<'_, '_>| {
        let bits = if node.has_attribute("data-rv-ways") {
            mask(node, "data-rv-ways")
        } else {
            1
        };
        (0..u64::BITS).filter(move |i| bits & (1u64 << i) != 0)
    };
    let mut suppliers = loans::Suppliers::new();
    let pointers: BTreeSet<_> = group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("header"))
        .filter(|n| {
            caption(*n, source).items[0]
                .text
                .starts_with(&format!("{}: &", n.attribute("data-rv-label").unwrap()))
        })
        .map(|n| n.attribute("data-rv-var").unwrap())
        .collect();
    // A transfer ending at a star delivers a value through
    // the pointer. Match the actual receiving dot by occurrence,
    // even on a row with several transfers to the same name.
    let occurrence = |d: &Details| {
        let fact = &d.items[0].fact;
        ["Event", "At", "StoreAt"]
            .into_iter()
            .find_map(|kind| fact[kind].as_u64().map(|id| (kind, id)))
    };
    let mut stars = BTreeSet::new();
    for dot in group.children().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot") && n.children().any(|m| m.has_tag_name("path"))
    }) {
        let slot = dot.attribute("data-rv-var").unwrap();
        assert!(pointers.contains(slot));
        let d = caption(dot, source);
        let id = occurrence(&d).expect("star without its own operation");
        assert!(stars.insert((slot, id)));
    }
    for mark in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("arrow"))
    {
        let event = mark.attribute("data-rv-event").unwrap();
        if !matches!(event, "borrow" | "move" | "copy") {
            continue;
        }
        let from = mark.attribute("data-rv-var").unwrap();
        let to = mark.attribute("data-rv-to").unwrap();
        let evidence = caption(mark, source);
        let site = evidence.pieces[0][0];
        let shaft = mark
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        if pointers.contains(to)
            && !occurrence(&evidence).is_some_and(|id| stars.contains(&(to, id)))
        {
            let at = if from == to {
                // Read the centre of the loop.
                let top = track(shaft).min().unwrap();
                let bottom = track(shaft).max().unwrap();
                assert!(top < bottom);
                (top + bottom) / 2
            } else {
                let at = track(shaft).next().unwrap();
                assert!(track(shaft).all(|y| y == at));
                at
            };
            let supply = loans::Supply {
                at,
                from,
                issue: (event == "borrow").then_some(site),
            };
            for visit in visits(mark) {
                assert!(suppliers
                    .entry((to, visit))
                    .or_default()
                    .insert(at, supply)
                    .is_none());
            }
        }
        if event != "borrow" {
            continue;
        }
        match shaft.attribute("stroke-width") {
            Some("4") => {
                exclusive_issues.insert(site);
            }
            Some("2") => {}
            _ => panic!("wrong borrow width"),
        }
        issues.entry(from).or_default().push(site);
    }
    // A receipt across a block close has two dots instead of an
    // arrow. Pair the source occurrence, declaration and brace before
    // using that transfer to explain any conflict in the edit tests.
    let mut sent = BTreeMap::new();
    let mut arrivals = BTreeMap::new();
    for dot in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
    {
        let text = dot.attribute("data-tooltip-text").unwrap();
        if text.contains(" is assigned an immutable reference to a string literal.") {
            let to = dot.attribute("data-rv-var").unwrap();
            let at = number(dot.first_element_child().unwrap(), "cy");
            assert!(pointers.contains(to));
            for visit in visits(dot) {
                let supply = loans::Supply {
                    at,
                    from: "literal",
                    issue: None,
                };
                assert!(suppliers
                    .entry((to, visit))
                    .or_default()
                    .insert(at, supply)
                    .is_none());
            }
        }
        let loan = text.starts_with("Rust borrows ") && text.contains(" for ");
        let receipt = text.contains(" gets the mutable reference from L");
        if !loan && !receipt && !text.ends_with(" moves out of the block.") {
            continue;
        }
        let d = caption(dot, source);
        let links = d.pieces.as_slice();
        let [start, end, brace] = links else {
            panic!("incomplete transfer across a close")
        };
        let key = [start[0], end[0], brace[0]];
        assert!(links.iter().all(|l| l.len() == 1));
        assert_eq!(source.token(key[2]), "}");
        assert!(key[1] < key[0] && key[0] < key[2]);
        let row = number(dot, "data-rv-line");
        if receipt {
            assert_eq!(row, key[2][0]);
            assert!(arrivals.insert(key, dot).is_none());
        } else {
            assert_eq!(row, key[0][0]);
            assert!(sent.insert(key, (dot, loan)).is_none());
        }
    }
    for (key, (sender, loan)) in sent {
        let receiver = arrivals.remove(&key).expect("lost block result");
        let from = sender.attribute("data-rv-var").unwrap();
        let to = receiver.attribute("data-rv-var").unwrap();
        let x = sender.attribute("data-rv-label").unwrap();
        let y = receiver.attribute("data-rv-label").unwrap();
        assert!(pointers.contains(to));
        let heading = group
            .children()
            .find(|node| {
                node.attribute("data-rv-kind") == Some("header")
                    && node.attribute("data-rv-var") == Some(to)
            })
            .unwrap();
        let title = caption(heading, source);
        assert_eq!(title.pieces[0], [key[1]]);
        assert!(title.items[0].text.starts_with(&format!("{y}: &mut ")));
        let expected = if !loan {
            assert!(pointers.contains(from));
            format!("{x} moves out of the block.")
        } else if pointers.contains(from) {
            format!("Rust borrows through {x} for {y}.")
        } else {
            format!("Rust borrows {x} mutably for {y}.")
        };
        assert_eq!(sender.attribute("data-tooltip-text").unwrap(), expected);
        assert_eq!(
            receiver.attribute("data-tooltip-text").unwrap(),
            format!("{y} gets the mutable reference from L{}.", key[0][0])
        );
        assert!(visits(sender).eq(visits(receiver)));
        let y = number(receiver.first_element_child().unwrap(), "cy");
        let at = number(sender.first_element_child().unwrap(), "cy");
        assert!(at < y);
        for visit in visits(receiver) {
            let supply = loans::Supply {
                at,
                from,
                issue: loan.then_some(key[0]),
            };
            assert!(suppliers
                .entry((to, visit))
                .or_default()
                .insert(y, supply)
                .is_none());
        }
        if loan {
            exclusive_issues.insert(key[0]);
            issues.entry(from).or_default().push(key[0]);
        }
    }
    assert!(arrivals.is_empty(), "receipt without a transfer");
    let mut loans = loans::Loans {
        issues,
        exclusive: exclusive_issues,
        suppliers,
        types: BTreeMap::new(),
    };
    let mut headers = BTreeMap::new();
    let mut copies = BTreeSet::new();
    // A named local asks rustc to supply the value. A wildcard
    // could inspect the place without ever copying its contents.
    let mut fresh = String::from("__rv_copy");
    while source.text.contains(&fresh) {
        fresh.push('_');
    }
    let load = format!("let {fresh} = *");
    positions::check(group, source);
    let mut visible_names = BTreeSet::new();
    let mut winners = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    let mut forks = BTreeMap::<(&str, usize), Vec<u64>>::new();
    let mut paths = BTreeMap::new();
    let mut bounds = BTreeMap::new();
    let mut joins = Vec::new();
    let mut tested = BTreeMap::<&str, Tested>::new();
    let mut dots = BTreeMap::<&str, Vec<(u64, usize)>>::new();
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
            assert!(circles.iter().all(|n| n.has_tag_name("circle")));
            let outer = match circles.as_slice() {
                [upper, lower] => {
                    assert_eq!(number(*upper, "cx"), number(*lower, "cx"));
                    let pair = (number(*upper, "cy"), number(*lower, "cy"));
                    assert!(pair.0 < pair.1);
                    assert_eq!(*bounds.entry(site).or_insert(pair), pair);
                    *lower
                }
                [one] if slot != "control" => *one,
                _ => panic!("unpaired rings"),
            };
            let ways = mask(mark, "data-rv-ways");
            let y = number(outer, "cy");
            if let Some(t) = tested.get_mut(slot) {
                assert!(t.split && circles.len() == 1);
                assert!(t.ring.replace((site, ways, y)).is_none());
            } else {
                joins.push((site, slot, ways, y, circles.len()));
            }
            let arms = forks.remove(&(slot, site)).expect("rings without legs");
            let mut union = 0;
            for &w in &arms {
                assert_eq!(union & w, 0);
                union |= w;
            }
            assert_eq!(union, mask(mark, "data-rv-ways"));
            assert_eq!(paths.entry(site).or_insert_with(|| arms.clone()), &arms);
        }
        // A rail answers which arm, never a use. Full strength
        // there can still show a settled state. The history reader
        // checks which intervening pieces are settled.
        let joining = matches!(kind, "connector" | "rail");
        let bare = joining && !mark.has_attribute("opacity");
        if kind == "scope" || joining && !bare {
            assert_eq!(mark.attribute("opacity"), Some("0.32"));
        } else {
            assert!(!mark.has_attribute("opacity"));
        }
        assert_eq!(mark.has_attribute("data-rv-state"), kind == "line" || bare);
        if bare {
            let path = mark
                .children()
                .find(|p| p.has_tag_name("polyline") && !p.has_attribute("class"))
                .unwrap();
            let end = path
                .attribute("points")
                .unwrap()
                .rsplit(',')
                .next()
                .unwrap();
            let y: usize = end.parse().unwrap();
            let (&row, _) = source
                .tracks
                .iter()
                .min_by_key(|(_, z)| y.abs_diff(usize::midpoint(*z.start(), *z.end()) + 5))
                .unwrap();
            let unfinished = group.children().any(|m| {
                m.attribute("data-rv-kind") == Some("scope")
                    && m.attribute("data-rv-var") == Some(slot)
                    && m.attribute("data-rv-line-end")
                        .is_some_and(|last| row < last.parse().unwrap())
            });
            assert!(!unfinished, "full ink for {name} on L{row}");
        }
        if kind == "leg" {
            for part in mark.children().filter(Node::is_element) {
                if matches!(part.attribute("data-rv-state"), Some("control" | "result")) {
                    assert!(!part.has_attribute("opacity"));
                } else {
                    assert!(!part.has_attribute("data-rv-state"));
                    assert_eq!(part.attribute("opacity"), Some("0.32"));
                }
            }
        }
        if matches!(kind, "line" | "scope" | "rail" | "connector") {
            assert!(!mark.has_attribute("pointer-events"));
            let mut paths = mark.children().filter(Node::is_element);
            let hit = paths.next().unwrap();
            assert!(hit.has_tag_name("polyline"));
            assert_eq!(hit.attribute("class"), Some("hit"));
            assert_eq!(number(hit, "stroke-width"), 13);
            let target = positions::heights(hit);
            assert!(target.len() == 2 && target[0] < target[1]);
            let ink: Vec<_> = paths.collect();
            assert!(matches!(ink.len(), 1 | 2));
            for path in ink {
                assert!(path.has_tag_name("polyline") && !path.has_attribute("class"));
                assert_eq!(target, positions::heights(path));
            }
        }
        if matches!(kind, "temporary" | "fork") {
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
        let transfer = dates::inspect(mark, source, &details);
        let a = number(mark, "data-rv-line");
        let b = number(mark, "data-rv-line-end");
        assert!(a <= b && source.tracks.contains_key(&a) && source.tracks.contains_key(&b));
        match kind {
            "leg" | "rail" => {
                let site = number(mark, "data-rv-choice");
                if kind == "leg" || slot == "control" {
                    assert_eq!(details.items.len(), 1);
                } else {
                    explanations(mark, &details.items[1..]);
                }
                assert_eq!(details.items[0].fact["Way"][0], site);
                let ways = mask(mark, "data-rv-ways");
                if kind == "leg" {
                    let list = forks.entry((slot, site)).or_insert_with(Vec::<u64>::new);
                    assert_eq!(details.items[0].fact["Way"][1], list.len());
                    list.push(ways);
                }
            }
            "header" if details.items[0].fact["TestColumn"].is_u64() => {
                assert_eq!(details.items.len(), 1);
                assert_eq!(details.pieces.len(), 2);
                let [control] = details.pieces[1][..] else {
                    panic!("split control keyword")
                };
                let keyword = match source.token(control).as_str() {
                    "if" => "if let",
                    "match" => "match",
                    _ => panic!("test without choice"),
                };
                let t = Tested {
                    start: details.items[0].fact["TestColumn"].as_u64().unwrap() as usize,
                    split: keyword == "if let",
                    ..Tested::default()
                };
                assert!(tested.insert(slot, t).is_none());
                let call = details.pieces[0]
                    .iter()
                    .map(|&s| source.token(s))
                    .collect::<String>();
                assert!(name.starts_with(&format!("{call} result")));
                assert_eq!(
                    details.items[0].text,
                    format!("The result of {call} is a temporary. The {keyword} tests this value.")
                );
            }
            "header" if details.items[0].fact["ResultColumn"].is_u64() => {
                assert_eq!(details.items.len(), 1);
                assert!(details.pieces.len() >= 2);
                let [keyword] = details.pieces[1][..] else {
                    panic!("split result keyword")
                };
                let word = source.token(keyword);
                assert!(matches!(word.as_str(), "if" | "match"));
                assert!(name.starts_with(&format!("{word} result")));
                let [left] = details.pieces[0][..] else {
                    panic!("split assignment name")
                };
                for site in &details.pieces[2..] {
                    let [token] = site[..] else {
                        panic!("split inner assignment name")
                    };
                    assert_eq!(
                        source.token(left).trim_start_matches("r#"),
                        source.token(token).trim_start_matches("r#")
                    );
                }
                assert_eq!(
                    details.items[0].text.contains("can still have a value"),
                    details.pieces.len() == 2
                );
                assert!(details.items[0].text.ends_with(&format!(
                    "the result of the {word} expression has a column of its own."
                )));
            }
            "header" => {
                assert_eq!((a, b), (f.heading.first, f.heading.first));
                let [token] = details.pieces[0][..] else {
                    panic!("declaration on several rows")
                };
                let reference = details.items[0].text.starts_with(&format!("{name}: &"));
                let pointer = details.items[0].text.starts_with(&format!("{name}: &mut "));
                if reference {
                    let title = &details.items[0].text;
                    let ty = title
                        .strip_prefix(&format!("{name}: "))
                        .unwrap()
                        .split_once(", which can be ")
                        .unwrap()
                        .0;
                    assert!(loans.types.insert(slot, ty.to_owned()).is_none());
                    if title.ends_with(", so reading it makes a copy.") {
                        assert!(title.contains(&format!(". *{name} is ")));
                        copies.insert(slot);
                    } else {
                        if title != &format!("{name}: &str, which can be copied.") {
                            let (source, rest) = title.split_once(", which can be ").unwrap();
                            let base = source.strip_prefix(&format!("{name}: &")).unwrap();
                            let ty = base.strip_prefix("mut ").unwrap_or(base);
                            let mode = if pointer { "moved" } else { "copied" };
                            assert_eq!(
                                rest,
                                format!("{mode}. You can’t move the {ty} out of *{name}.")
                            );
                        }
                    }
                }
                let fixed = details.items.len() == 2;
                assert!(headers
                    .insert(slot, (a, name, token, reference, pointer, fixed))
                    .is_none());
            }
            "stem" => {
                assert_eq!(mask(mark, "data-rv-ways"), 3);
                assert_eq!(details.pieces.len(), 4);
                assert_eq!(details.items[0].fact["OneEnd"].as_array().unwrap().len(), 3);
                let tips = group
                    .children()
                    .filter(|n| {
                        n.attribute("data-rv-event") == Some("end_borrow")
                            && n.attribute("data-rv-var") == Some(slot)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(tips.len(), 2);
                let height = number(
                    mark.children().find(|n| n.has_tag_name("circle")).unwrap(),
                    "cy",
                );
                for (i, t) in tips.into_iter().enumerate() {
                    let evidence = caption(t, source);
                    assert_eq!(mask(t, "data-rv-ways"), 1 << i);
                    assert_eq!(
                        evidence.pieces,
                        [
                            details.pieces[0].clone(),
                            details.pieces[2 + i].clone(),
                            details.pieces[1].clone()
                        ]
                    );
                    let shaft = t
                        .children()
                        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
                        .unwrap();
                    let points = shaft
                        .attribute("points")
                        .unwrap()
                        .split_whitespace()
                        .collect::<Vec<_>>();
                    assert_eq!(points.len(), 3);
                    let tip = points[2]
                        .split_once(',')
                        .unwrap()
                        .1
                        .parse::<usize>()
                        .unwrap();
                    assert_eq!(tip.abs_diff(height), 36);
                    assert_eq!(tip < height, i == 0);
                }
            }
            "arrow" => {
                assert!(mark.has_attribute("data-rv-to"));
                assert!(mark.has_attribute("data-rv-event"));
                assert!(mark.children().any(|n| n.has_tag_name("polygon")));
            }
            "dot" => {
                let y = number(mark.first_element_child().unwrap(), "cy");
                if mark.has_attribute("data-rv-ways") {
                    dots.entry(slot)
                        .or_default()
                        .push((mask(mark, "data-rv-ways"), y));
                }
                let triangle = mark
                    .children()
                    .any(|n| n.attribute("class") == Some("notch"));
                assert_eq!(triangle, mark.attribute("data-rv-drop") == Some("true"));
                let hollow = mark
                    .children()
                    .any(|n| n.attribute("class") == Some("possible"));
                assert_eq!(hollow, mark.attribute("data-rv-drop") == Some("may"));
                if let Some(t) = tested.get_mut(slot) {
                    assert!(!hollow && details.items.len() == 1);
                    t.dot(
                        &details.items[0].fact,
                        mask(mark, "data-rv-ways"),
                        y,
                        triangle,
                    );
                }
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
            }
            "connector" if mark.has_attribute("data-rv-ways") => explanations(mark, &details.items),
            "connector" => {
                let [message] = &details.items[..] else {
                    panic!("one expression fact")
                };
                assert!(
                    message.fact["Between"].is_array() || message.fact["Departure"].is_number()
                );
                assert!(message.fact.get("Gap").is_none());
                assert!(
                    !message.text.contains("You can ") && !message.text.contains("you can’t use ")
                );
            }
            "scope" => {
                let &(heading, label, token, ..) = headers.get(slot).unwrap();
                assert!(heading <= a && a < b && a <= token[0] && token[0] <= b);
                assert_eq!(label, name);
                assert_eq!(details.pieces.len(), 2);
                assert_eq!(details.pieces[0], [token]);
                let [last] = details.pieces[1][..] else {
                    panic!("expected a semicolon")
                };
                assert_eq!(last[0], b);
                assert_eq!(source.token(last), ";");
                assert_eq!(details.items.len(), 1);
                assert_eq!(
                    details.items[0].text,
                    format!("{name} comes into scope after the ; on L{b}.")
                );
            }
            "line" => {
                let &(heading, label, token, reference, pointer, _) =
                    headers.get(slot).expect("stroke with no binding");
                let spelling = source.token(token);
                assert_eq!(details.pieces[0], [token]);
                let mut details = details;
                if details.items.len() == 2 {
                    assert!(a == b && details.items[0].fact["Inline"].is_array());
                    let way = details.items.pop().unwrap();
                    assert!(way.fact["Way"].is_array());
                    assert_eq!(way.pieces.len(), 1);
                    // Follow only the answer's witnesses below.
                    if !details.items[0].pieces.contains(&way.pieces[0]) {
                        assert_eq!(way.pieces[0], details.pieces.len());
                        details.pieces.pop();
                    }
                }
                assert_eq!(details.items.len(), 1);
                let sentence = &details.items[0].text;
                let other = if (sentence.contains(" here ") || sentence.contains(". Here "))
                    && sentence.contains(" means ")
                {
                    let [by] = details.pieces[1][..] else {
                        panic!("long shadow link")
                    };
                    assert!(token < by);
                    Some(by)
                } else {
                    None
                };
                let loss_links = 4 + usize::from(other.is_some());
                let inline = if a == b {
                    // An inline answer also underlines the final token
                    // of the completed statement. Its closing brace
                    // may already be the witness for a lost reference.
                    let [mark] = details.pieces.last().expect("inline anchor")[..] else {
                        panic!("long anchor")
                    };
                    assert_eq!(mark[0], a);
                    assert!(matches!(source.token(mark).as_str(), ";" | "}"));
                    let shared = sentence.contains(" went out of scope on L")
                        && details.pieces.len() == loss_links;
                    if !shared {
                        assert_eq!(details.items[0].pieces.pop(), Some(details.pieces.len()));
                        details.pieces.pop();
                    }
                    Some(source.bytes(mark).end)
                } else {
                    None
                };
                assert_eq!(label, name);
                assert!(a <= b && a >= heading);
                let question = loans.ask(
                    source,
                    mark,
                    &headers,
                    slot,
                    &spelling,
                    other,
                    &details,
                    transfer,
                    visits(mark),
                );
                let (read, exclusive) = (question.read, question.exclusive);
                // Check every break offered by the line.
                for row in a..b.max(a + 1) {
                    let byte = inline.unwrap_or_else(|| source.physical[row]);
                    r.gaps.push(Gap {
                        function: f.name.clone(),
                        name: name.to_owned(),
                        row,
                        inline,
                        full: read,
                        exclusive,
                        may_be_empty: question.may_be_empty,
                        borrowed_mutably: question.active_mut,
                        borrowed_immutably: question.active_shared,
                    });
                    // A numbered heading is a display label. The edit
                    // spells the actual declaration and can test only
                    // the one selected here. Every hidden line must
                    // point to that selected declaration's own line.
                    if let Some(winner) = other {
                        assert!(!read && !exclusive);
                        winners.insert((byte, winner));
                        continue;
                    }
                    assert!(visible_names.insert((byte, token)));
                    if oracle {
                        question.check(source, byte, "let _ = &");
                        question.check(source, byte, "let _ = &mut ");
                        r.probes += 2;
                        if pointer {
                            question.check(source, byte, "let _ = &*");
                            question.check(source, byte, "let _ = &mut *");
                            r.probes += 2;
                        } else if reference {
                            question.check(source, byte, "");
                            r.probes += 1;
                        }
                        // Before initialization a typed dereference
                        // may lack an expected type (let q; ...).
                        if copies.contains(slot)
                            && (read
                                || question.moved()
                                || !question.active.is_empty()
                                || question.lost_borrow())
                        {
                            question.check(source, byte, &load);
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
    for test in tested.into_values() {
        test.verify(&bounds, &paths);
    }
    // A new destination can show *all* the legs with just a join.
    // Its first dot on a visit belongs to exactly one alternative.
    // An older occupant precedes this choice, so its first dot also
    // occurs on visits taking every other arm of this choice.
    let mut new = BTreeSet::new();
    for (site, slot, ways, end, count) in joins {
        let pair = bounds.get(&site);
        if let Some(&(_, b)) = pair {
            assert_eq!(end, b);
        }
        if slot == "control" {
            assert_eq!(count, 2);
            continue;
        }
        if count == 1 {
            assert!(new.insert(site));
        }
        let arms = &paths[&site];
        for bit in (0..64).map(|i| 1_u64 << i).filter(|p| ways & p != 0) {
            let &(support, first) = dots[slot]
                .iter()
                .filter(|&&(mask, _)| mask & bit != 0)
                .min_by_key(|&&(_, y)| y)
                .unwrap();
            assert!(first < end);
            if let Some(&(a, _)) = pair {
                assert_ne!(first, a);
                assert_eq!(count, if first < a { 2 } else { 1 });
            }
            if count == 1 {
                let leg = arms.iter().find(|&&w| w & bit != 0).unwrap();
                assert_eq!(support & !leg, 0);
            } else {
                assert!(arms.iter().all(|&w| support & w != 0));
            }
        }
    }
    assert!(
        winners.is_subset(&visible_names),
        "shadow without visible declaration"
    );
}

pub fn verify(src: &str, rv: &Rustviz, oracle: bool) -> Report {
    verify_timeline(src, rv, &rv.timeline_panel_string(), oracle)
}

pub fn verify_timeline(src: &str, rv: &Rustviz, right: &str, oracle: bool) -> Report {
    let normalized = normalized(src);
    let left = rv.code_panel_string();
    let code = panel(&left, "code", rv.height());
    let source = Source::read(&normalized, &code, rv.inventory());
    let timeline = panel(right, "timeline", rv.height());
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
        if let Some(s) = &f.notice_site {
            assert!(matches!(f.decision, Decision::Outside));
            assert!(s.start >= f.heading.start && s.start < s.end);
            assert!(normalized.get(s.start..s.end).is_some());
            let line = |i| {
                normalized.as_bytes()[..i]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count()
                    + 1
            };
            assert_eq!((s.first, s.last), (line(s.start), line(s.end - 1)));
        }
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
                ref dimension,
                measured,
                limit,
            } => {
                assert!(measured > limit);
                Some(match dimension.as_str() {
                    "page" | "marks" => Notice::PageLimit,
                    _ => Notice::TooLong,
                })
            }
            Decision::Outside => match f.notice {
                Some(
                    kind @ (Notice::EarlyReturn
                    | Notice::Loop
                    | Notice::Generic
                    | Notice::NamedLifetime
                    | Notice::Destructure
                    | Notice::And
                    | Notice::Or
                    | Notice::IfWildcard
                    | Notice::Guard
                    | Notice::PatternOr
                    | Notice::PatternRange
                    | Notice::PatternConstant
                    | Notice::CoveredArm
                    | Notice::WildSubject
                    | Notice::WildValue
                    | Notice::SingleCase
                    | Notice::UnitArgument
                    | Notice::FormatArgument
                    | Notice::VectorRepeat
                    | Notice::Unreachable
                    | Notice::EmptyTest
                    | Notice::StringComparison
                    | Notice::NotPosition
                    | Notice::TestChoice
                    | Notice::CalculationChoice
                    | Notice::AssignmentValue),
                ) => {
                    assert!(f.notice_site.is_some());
                    Some(kind)
                }
                Some(Notice::IfArgument) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("if") && tail.contains('('));
                    Some(Notice::IfArgument)
                }
                Some(Notice::MatchArgument) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("match") && tail.contains('('));
                    Some(Notice::MatchArgument)
                }
                Some(Notice::IfWithReference) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("if") && tail.contains('('));
                    Some(Notice::IfWithReference)
                }
                Some(Notice::MatchWithReference) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("match") && tail.contains('('));
                    Some(Notice::MatchWithReference)
                }
                Some(Notice::PatternBinding) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(
                        tail.contains("match") || (tail.contains("if") && tail.contains("let"))
                    );
                    Some(Notice::PatternBinding)
                }
                Some(Notice::PatternFields) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("match") || tail.contains("let"));
                    assert!(tail.contains('(') || tail.contains('{'));
                    Some(Notice::PatternFields)
                }
                Some(Notice::BlockAssignment) => {
                    assert!(normalized[f.heading.end..].contains('='));
                    Some(Notice::BlockAssignment)
                }
                Some(Notice::MutableBlock) => {
                    assert!(normalized[f.heading.end..].contains('{'));
                    Some(Notice::MutableBlock)
                }
                Some(Notice::Impl) => {
                    assert!(normalized[..f.heading.start].contains("impl"));
                    Some(Notice::Impl)
                }
                Some(Notice::DropCall) => {
                    assert!(normalized[f.heading.end..].contains("drop"));
                    Some(Notice::DropCall)
                }
                Some(Notice::VectorElements) => {
                    assert!(normalized[f.heading.end..].contains("vec"));
                    Some(Notice::VectorElements)
                }
                Some(Notice::Substitution) => {
                    assert!(normalized.chars().any(|c|matches!(c,'\0'..='\u{8}'|'\u{b}'|'\u{c}'|'\u{e}'..='\u{1f}'|'\u{fffe}'|'\u{ffff}')));
                    Some(Notice::Substitution)
                }
                _ => Some(Notice::Outside),
            },
            Decision::Unchecked => panic!("compiler and source disagree: {f:?}"),
            Decision::InternalError => panic!("failed drawing: {f:?}"),
        };
        assert_eq!(f.drawn, matches!(f.decision, Decision::Inside), "{f:?}");
        assert_eq!(f.notice, expected, "{f:?}");
        if let Some(reason) = expected {
            reasons
                .entry(reason)
                .or_default()
                .push(format!("`{}`", source.title(f, rv.inventory())));
        }
    }
    assert!(groups.next().is_none(), "extra timeline");
    assert_eq!(ids.len(), source.tracks.len() + r.marks);
    assert_eq!(reasons.len(), rv.notes().len());
    for ((kind, names), note) in reasons.into_iter().zip(rv.notes()) {
        let reason = match kind {
            Notice::Outside => "RustViz doesn't cover everything used here yet",
            Notice::EarlyReturn => "this version shows `return` only at the end of the function",
            Notice::Loop => "this version doesn’t show loops",
            Notice::Generic => "this version doesn’t show generic functions",
            Notice::NamedLifetime => "this version doesn’t show named lifetime parameters",
            Notice::Destructure => "a `let` statement uses a destructuring pattern",
            Notice::And => "this version doesn’t show `&&`",
            Notice::Or => "this version doesn’t show `||`",
            Notice::IfWildcard => "this version doesn’t show `if let _`",
            Notice::Guard => "a `match` arm has a guard",
            Notice::PatternOr => "a pattern uses `|`",
            Notice::PatternRange => "a pattern uses a range",
            Notice::PatternConstant => "a pattern names a constant",
            Notice::CoveredArm => "earlier patterns already cover a `match` arm",
            Notice::WildSubject => {
                "this version shows a lone `_` arm only when matching a variable"
            }
            Notice::WildValue => {
                "this version shows a lone `_` arm only when the `match` has type `()`"
            }
            Notice::SingleCase => {
                "this version doesn’t show a single `match` arm with a pattern other than `_`"
            }
            Notice::UnitArgument => "an `if` or `match` supplies `()` as an argument",
            Notice::FormatArgument => {
                "this version needs a variable name for each formatting argument"
            }
            Notice::VectorRepeat => "this version doesn’t show `vec![value; count]`",
            Notice::Unreachable => "this version doesn’t show `unreachable!`",
            Notice::EmptyTest => "this version doesn’t show the `is_empty` method",
            Notice::StringComparison => "this version doesn’t show comparisons of strings",
            Notice::NotPosition => {
                "this version shows `!` only when it reverses the whole `if` test"
            }
            Notice::TestChoice => "an `if` or `match` occurs inside another test",
            Notice::CalculationChoice => "an `if` or `match` is part of a calculation",
            Notice::AssignmentValue => {
                "a `let` uses an assignment containing an `if` or `match` as its value"
            }
            Notice::IfArgument => "an `if` stands inside an argument",
            Notice::MatchArgument => "a `match` stands inside an argument",
            Notice::IfWithReference => {
                "an `if` supplies an argument to a call that takes a reference"
            }
            Notice::MatchWithReference => {
                "a `match` supplies an argument to a call that takes a reference"
            }
            Notice::PatternBinding => "this version doesn’t show patterns that bind a name",
            Notice::PatternFields => {
                "this version doesn’t show patterns with fields, such as `Some(_)`"
            }
            Notice::BlockAssignment => "an assignment has a block on the right",
            Notice::MutableBlock => "a block gives a mutable reference",
            Notice::Impl if names.len() == 1 => "it’s inside an `impl`",
            Notice::Impl => "each is inside an `impl`",
            Notice::DropCall if names.len() == 1 => "it calls `drop`",
            Notice::DropCall => "each calls `drop`",
            Notice::VectorElements if names.len() == 1 => "it uses `vec!` with elements",
            Notice::VectorElements => "each uses `vec!` with elements",
            Notice::Repeated | Notice::DropHint => panic!("single-file 2024 example"),
            Notice::Substitution => "some characters in this file can’t be shown exactly",
            Notice::Crowded => "too much happens on one line",
            Notice::TooLong if names.len() == 1 => "it’s too long",
            Notice::TooLong => "they’re too long",
            Notice::PageLimit => "the page would be too large",
            Notice::Unchecked | Notice::InternalError => unreachable!(),
        };
        assert_eq!(
            note,
            &format!("Not drawn, because {reason}: {}.", names.join(", "))
        );
    }
    r
}
