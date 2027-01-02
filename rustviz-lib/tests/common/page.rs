//! Read the installed plugin's public result, including empty pages.
//! These tests use only the two SVGs, public inventory and source.
//! The stricter history-to-geometry comparison runs in the plugin.
mod dates;
mod positions;

mod fields;
mod patterns;
mod variants;
use super::rustc::diagnostics;
use roxmltree::{Document, Node};
use rustviz_lib::{Decision, FieldLimit, Function, Notice, Rustviz};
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
    pub partial: bool,
    pub exclusive: bool,
    pub may_be_empty: bool,
    pub may_have_moved: bool,
    pub borrowed_mutably: bool,
    pub borrowed_immutably: bool,
}

fn number(el: Node<'_, '_>, key: &str) -> usize {
    el.attribute(key)
        .unwrap_or_else(|| panic!("missing {key} on {:?}", el.tag_name()))
        .parse()
        .unwrap()
}

fn supply_track(arrow: Node<'_, '_>) -> usize {
    let shaft = arrow
        .children()
        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
        .unwrap();
    let y = track(shaft).next().unwrap();
    assert!(track(shaft).all(|v| v == y));
    y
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
    variables: BTreeSet<[usize; 3]>,
    tracks: BTreeMap<usize, std::ops::RangeInclusive<usize>>,
    ends: std::cell::OnceCell<(usize, dates::Ends)>,
}

impl<'a> Source<'a> {
    fn read(text: &'a str, code: &Document<'_>, inventory: &[Function]) -> Self {
        let mut variables = BTreeSet::new();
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
            let mut line = String::new();
            let mut column = 0;
            for run in gutter
                .next_siblings()
                .skip(1)
                .flat_map(|n| n.descendants())
                .filter(Node::is_text)
            {
                let text = run.text().unwrap();
                let start = column;
                column += text.encode_utf16().count();
                if run.parent().unwrap().attribute("class") == Some("var") {
                    variables.insert([i, start, column]);
                }
                line.push_str(text);
            }
            let prefix = comments.directives.get(&i).map_or(raw, |&end| &raw[..end]);
            assert_eq!(line, displayed(prefix), "source row {i}");
            visible.push(line);
        }
        assert!(printed.next().is_none(), "extra source row");
        Self {
            text,
            physical,
            visible,
            variables,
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
        if let Some(at) = item.fact.get("At") {
            assert!(mark.has_attribute("data-rv-ways"));
            let span = &d.pieces[item.pieces[0] - 1];
            let mut key = source.bytes(span[0]).start..source.bytes(*span.last().unwrap()).end;
            assert_eq!(at.as_array().unwrap().len(), 3);
            if matches!(at[2].as_str(), Some("Read" | "Load" | "Borrow")) && span.len() == 1 {
                let to = item.pieces.get(1).map(|&k| d.pieces[k - 1][0]);
                key = source.bytes(source.occurrence(span[0], to));
            }
            assert_eq!(at[0], key.start);
            assert_eq!(at[1], key.end);
            assert!(matches!(
                at[2].as_str().unwrap(),
                "Enter"
                    | "Empty"
                    | "Mention"
                    | "Read"
                    | "Load"
                    | "Borrow"
                    | "Compute"
                    | "Call"
                    | "Build"
                    | "Save"
                    | "Write"
                    | "WriteField"
                    | "Drop"
                    | "Return"
            ));
        }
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

fn sign_endpoint(arrow: Node<'_, '_>, enter: bool) -> (usize, usize) {
    let mut points = arrow
        .first_element_child()
        .unwrap()
        .attribute("points")
        .unwrap()
        .split_whitespace();
    let pt = (if enter {
        points.next_back()
    } else {
        points.next()
    })
    .unwrap();
    let (u, v) = pt.split_once(',').unwrap();
    (u.parse().unwrap(), v.parse().unwrap())
}

// On a branching page a result after a selected input has
// a separate sign. An ordinary call can instead have several
// returns on disjoint visits. Pair every other sign with one
// endpoint using both its coordinates and its visit set.
fn projected_signs<'a>(
    group: Node<'a, 'a>,
    result: Node<'a, 'a>,
    source: &Source<'_>,
    endpoints: &[(bool, Node<'a, 'a>)],
) {
    let key = result.attribute("data-rv-var").unwrap();
    let support = mask(result, "data-rv-ways");
    let d = caption(result, source);
    let path = &d.pieces[0];
    let start = source.bytes(path[0]).start as u64;
    let fact = &d.items[0].fact;
    let separate = fact["At"].is_array();
    let at = if separate {
        &fact["At"][0]
    } else {
        &fact["Function"]
    };
    assert_eq!(at.as_u64(), Some(start));
    let position = |n: Node<'_, '_>| {
        let hit = n.first_element_child().unwrap();
        (number(hit, "x") + 10, number(hit, "y") + 13)
    };
    let mut signs: Vec<_> = group
        .children()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("fn")
                && n.attribute("data-rv-var") == Some(key)
                && (!separate || n != &result)
        })
        .collect();
    let mut visits = 0;
    for &sign in &signs {
        let bits = mask(sign, "data-rv-ways");
        assert_eq!(bits & support, bits);
        let input = caption(sign, source);
        assert!(input.pieces.contains(path));
        if separate && bits != support && input.pieces.get(1) == Some(path) {
            assert!(position(sign).1 < position(result).1);
            visits |= bits;
        }
    }
    for &(enter, arrow) in endpoints {
        let (u, v) = sign_endpoint(arrow, enter);
        if !enter {
            assert_eq!(arrow.attribute("data-rv-event"), Some("end_borrow"));
        }
        let endpoint = signs
            .iter()
            .position(|&n| {
                let (x, y) = position(n);
                x.abs_diff(u) == 10
                    && y == v
                    && mask(n, "data-rv-ways") == mask(arrow, "data-rv-ways")
            })
            .expect("own sign for the argument or return");
        signs.swap_remove(endpoint);
    }
    if !separate {
        assert!(signs.is_empty(), "extra attached function sign");
        return;
    }
    for sign in signs {
        let d = caption(sign, source);
        let branch = dates::supply(source, d.pieces[0][0]);
        assert!(d.items[0].text.starts_with(&format!("{branch} supplies ")));
        assert_eq!(&d.pieces[1], path);
    }
    assert_eq!(visits, support);
}

// Recover the chosen input from the public geometry on an
// ordinary call. At a selection check each receipt separately.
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
        let text = if name.ends_with(']') {
            format!("The immutable reference to {name} isn’t used.")
        } else {
            format!("The immutable reference that {name} returns isn’t used.")
        };
        let mutable = format!("The mutable reference that {name} returns isn’t used.");
        if [text, mutable]
            .iter()
            .any(|t| sign.attribute("data-tooltip-text") == Some(t))
        {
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
        let projected = sign.has_attribute("data-rv-ways");
        let at_call = endpoints.remove(id).unwrap_or_default();
        if projected {
            projected_signs(group, sign, source, &at_call);
            if d.items[0].fact["At"].is_array() {
                continue;
            }
        }
        let mut incoming = BTreeMap::new();
        let mut ends = BTreeMap::new();
        let mut paid = BTreeMap::new();
        for (input, arrow) in at_call {
            let at = sign_endpoint(arrow, input);
            // Disjoint arrows can share a height. Order the
            // operands by their own facts and check both axes.
            let details = caption(arrow, source);
            let fact = &details.items[0].fact;
            if input {
                let k = if projected {
                    // Projected inputs are ordered by written occurrence.
                    // A save on one arm would need a separate sign above.
                    let start = source.bytes(details.pieces[0][0]).start as u64;
                    assert_eq!(mask(sign, "data-rv-ways"), mask(arrow, "data-rv-ways"));
                    assert_eq!(
                        fact["At"][0].as_u64().or_else(|| fact["DirectAt"].as_u64()),
                        Some(start)
                    );
                    start
                } else {
                    fact["Event"]
                        .as_u64()
                        .or_else(|| fact["Direct"][0].as_u64())
                        .unwrap()
                };
                assert!(incoming.insert(k, (at, arrow)).is_none());
            } else {
                assert_eq!(arrow.attribute("data-rv-event"), Some("end_borrow"));
                let key = if projected {
                    // One issue can end at one call for two reasons.
                    // Each visit must pay for it at most once.
                    let return_at = fact
                        .get("ReleaseAt")
                        .or_else(|| fact.get("ReleaseOn"))
                        .unwrap();
                    let issue = return_at[0].as_u64().unwrap();
                    assert_eq!(return_at[1], d.items[0].fact["Function"]);
                    assert_eq!(details.pieces[0], d.pieces[0]);
                    let bits = mask(arrow, "data-rv-ways");
                    let mut record = |issue, visits| {
                        let seen = paid.entry(issue).or_insert(0u64);
                        assert_eq!(*seen & visits, 0);
                        *seen |= visits;
                    };
                    if fact.get("ReleaseOn").is_some() {
                        for (bit, links) in releases::split(arrow, &details) {
                            assert_eq!(links[0], d.pieces[0]);
                            record(source.bytes(links[1][0]).start as u64, bit);
                        }
                    } else {
                        assert_eq!(source.bytes(details.pieces[1][0]).start as u64, issue);
                        record(issue, bits);
                    }
                    (issue, bits)
                } else {
                    (fact["Release"].as_u64().unwrap(), 0)
                };
                assert!(ends.insert(key, at).is_none());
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
            assert_eq!(fact["At"][2], "Call");
            let site = fact["At"][0].as_u64().unwrap() as usize;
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

// Each receipt has one supplier per visit. There can be
// several at a written break, including indirect suppliers.
fn visits(node: Node<'_, '_>) -> impl Iterator<Item = u32> {
    let bits = if node.has_attribute("data-rv-ways") {
        mask(node, "data-rv-ways")
    } else {
        1
    };
    (0..u64::BITS).filter(move |i| bits & (1u64 << i) != 0)
}

fn figure(group: Node<'_, '_>, f: &Function, source: &Source<'_>, oracle: bool, r: &mut Report) {
    releases::check(group, source);
    // The diagram paints lines first. Recover possible issues for
    // the subject of each line independently of the text on it.
    let mut issues: BTreeMap<_, Vec<[usize; 3]>> = BTreeMap::new();
    let mut exclusive_issues = BTreeSet::new();
    let places = fields::Places::read(group, source);
    let mut suppliers = loans::Suppliers::new();
    let pointers = &places.pointers;
    // A transfer ending at a star delivers a value through
    // the pointer. Match the actual receiving dot by occurrence,
    // even on a row with several transfers to the same name.
    #[derive(serde::Deserialize, PartialEq, Eq, PartialOrd, Ord)]
    enum Operation {
        Event(usize),
        At(usize, usize, String),
        StoreAt(usize),
    }
    let occurrence =
        |d: &Details| serde_json::from_value::<Operation>(d.items[0].fact.clone()).ok();
    let mut stars = BTreeSet::new();
    for dot in group.children().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot") && n.children().any(|m| m.has_tag_name("path"))
    }) {
        let slot = dot.attribute("data-rv-var").unwrap();
        assert!(pointers.contains(places.base(slot)));
        let d = caption(dot, source);
        let id = occurrence(&d).expect("star without its own operation");
        assert!(stars.insert((slot, id)));
    }
    dates::results::suppliers(group, source, &mut suppliers, &mut exclusive_issues);
    let mut tests = BTreeMap::new();
    for dot in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
    {
        if dates::index(source).1.subjects.is_empty() {
            break;
        }
        let evidence = caption(dot, source);
        let Some((site, mutable)) = source.address_read(&evidence) else {
            continue;
        };
        let issued = evidence.items[0].fact["At"][2] == "Borrow";
        let at = number(dot.first_element_child().unwrap(), "cy");
        assert!(tests.insert(site, (at, issued)).is_none());
        if issued {
            if mutable {
                exclusive_issues.insert(site);
            }
            for place in places.affected(dot.attribute("data-rv-var").unwrap()) {
                issues.entry(place).or_default().push(site);
            }
        } else {
            assert!(!mutable)
        }
    }
    for mark in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("arrow"))
    {
        let event = mark.attribute("data-rv-event").unwrap();
        if !matches!(event, "borrow" | "move" | "copy" | "slice") {
            continue;
        }
        let from = mark.attribute("data-rv-var").unwrap();
        let to = mark.attribute("data-rv-to").unwrap();
        let evidence = caption(mark, source);
        let site = source.occurrence(evidence.pieces[0][0], evidence.pieces.get(1).map(|v| v[0]));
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
            let binding = source.borrowed_base(site).map(|base| {
                let (read, issued) = tests[&base];
                assert!(read < at);
                loans::Binding {
                    base,
                    receipt: site,
                    read,
                    issued,
                }
            });
            let issue = event == "borrow"
                && (binding.is_none() || evidence.items[0].fact["At"][2] == "Borrow");
            let supply = loans::Supply {
                at,
                from: places.base(from),
                issue: issue.then_some(site),
                binding,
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
        if source.borrowed_base(site).is_none() {
            for place in places.affected(from) {
                issues.entry(place).or_default().push(site);
            }
        }
    }
    // Match the origin link on a reference stroke to the arrow
    // that delivered the result, including when a later name is a copy.
    let mut string_inputs = BTreeSet::new();
    let mut mutable_strings = BTreeSet::new();
    let mut vectors_of_strings = BTreeSet::new();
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
        } else if d.items[0]
            .text
            .starts_with(&format!("{name}: &mut String,"))
        {
            mutable_strings.insert(slot);
        } else if d.items[0].text.starts_with(&format!("{name}: &str,")) {
            slices.insert(slot);
        } else if ["Vec<String>", "&Vec<String>", "&mut Vec<String>"]
            .iter()
            .any(|ty| d.items[0].text.starts_with(&format!("{name}: {ty},")))
        {
            vectors_of_strings.insert(slot);
        }
    }
    let mut returns = loans::Results {
        slices,
        ..Default::default()
    };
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
        let indexed = call.ends_with(']');
        let sliced = mark.attribute("data-rv-event") == Some("slice");
        let (converted, passed, returned) = if indexed {
            (
                format!("{to} is assigned a slice of the String at {call}."),
                format!("A slice of the String at {call} is passed to {to}."),
                format!("The caller receives a slice of the String at {call}."),
            )
        } else {
            (format!("{call} returns an immutable reference to a String. {to} is assigned a slice of that String."),
             format!("{call} returns an immutable reference to a String. A slice of that String is passed to {to}."),
             format!("{call} returns an immutable reference to a String. The caller receives a slice of that String."))
        };
        let direct = if indexed && (pointers.contains(slot) || sliced) {
            let base = loans::indexed(source, call, &d.pieces[0]);
            assert_eq!(d.pieces.len(), 3);
            let mut inputs = group.children().filter(|node| {
                node.attribute("data-rv-kind") == Some("arrow")
                    && node.attribute("data-rv-to") == mark.attribute("data-rv-var")
                    && node.attribute("data-rv-label") == Some(base)
                    && caption(*node, source).pieces.get(1) == Some(&d.pieces[0])
                    && d.pieces[2].iter().any(|[n, a, b]| {
                        let [row, start, end] = caption(*node, source).pieces[0][0];
                        *n == row && *a <= start && end <= *b
                    })
            });
            let input = inputs.next().expect("receiver of index");
            assert!(inputs.next().is_none());
            let from = input.attribute("data-rv-var").unwrap();
            if sliced {
                assert!(vectors_of_strings.contains(from));
                if !pointers.contains(from) {
                    assert_eq!(input.attribute("data-rv-event"), Some("borrow"));
                    let text = caption(input, source);
                    let sentence = &text.items[0].text;
                    assert!(
                        sentence.starts_with(&format!(
                            "Rust borrows {base} immutably to take a slice of {call} for {to}."
                        )),
                        "{sentence}"
                    );
                }
            }
            let expected = if pointers.contains(from) {
                format!("{to} is assigned a reference to {call}.")
            } else {
                assert_eq!(input.attribute("data-rv-event"), Some("borrow"));
                format!("{to} is assigned a reference into {base}.")
            };
            if !sliced {
                assert!(d.items[0].text.starts_with(&expected), "{expected}");
            }
            expected
        } else {
            format!("{to} is assigned the immutable reference that {call} returns.")
        };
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
            let prefix = format!(
                "{to} is assigned the mutable reference that {call} returns. By {call}’s signature, using {to} keeps "
            );
            if let Some(rest) = text.strip_prefix(&prefix) {
                let owner = rest
                    .strip_suffix(" borrowed.")
                    .expect("owner of mutable loan");
                assert!(pointers.contains(slot));
                let [origin, _, operands @ ..] = d.pieces.as_slice() else {
                    panic!("missing mutable result")
                };
                assert!(!operands.is_empty(), "missing mutable argument");
                // A later use can require every loan passed to the
                // call. Pair the input arrows with the argument links
                // by position, even when they share a line or track.
                let function = mark.attribute("data-rv-var").unwrap();
                let mut inputs = group
                    .children()
                    .filter(|arrow| {
                        arrow.attribute("data-rv-event") == Some("borrow")
                            && arrow.attribute("data-rv-to") == Some(function)
                    })
                    .collect::<Vec<_>>();
                let mut sites = BTreeMap::new();
                let mut names = Vec::new();
                let mut previous = 0;
                for operand in operands {
                    let start = source.bytes(operand[0]).start;
                    assert!(previous <= start);
                    previous = source.bytes(*operand.last().unwrap()).end;
                    let mut within = inputs.iter().enumerate().filter(|(_, arrow)| {
                        let [row, a, b] = caption(**arrow, source).pieces[0][0];
                        operand
                            .iter()
                            .any(|&[n, x, y]| row == n && x <= a && b <= y)
                    });
                    let (index, _) = within.next().expect("missing mutable borrow");
                    assert!(within.next().is_none());
                    let arrow = inputs.remove(index);
                    let base = arrow.attribute("data-rv-var").unwrap();
                    let input = caption(arrow, source);
                    let site = input.pieces[0][0];
                    assert!(exclusive_issues.contains(&site));
                    let selector = places.selected.get(&site);
                    names.push(match selector {
                        Some((path, name)) => {
                            assert_eq!(input.pieces.get(1), Some(path));
                            assert!(source.bytes(*path.last().unwrap()).end <= previous);
                            name.as_str()
                        }
                        None => arrow.attribute("data-rv-label").unwrap(),
                    });
                    assert_eq!(
                        input.pieces.get(1 + usize::from(selector.is_some())),
                        Some(origin)
                    );
                    assert!(visits(mark).eq(visits(arrow)));
                    assert!(sites.insert(site, places.base(base)).is_none());
                }
                assert!(inputs.is_empty());
                let expected = match names.as_slice() {
                    [x] => (*x).to_owned(),
                    [a, b] => format!("{a} and {b}"),
                    [xs @ .., last] => format!("{}, and {last}", xs.join(", ")),
                    [] => unreachable!(),
                };
                assert_eq!(owner, expected);
                returns.link(function, origin[0], call, Some(expected));
                assert!(returns.mutable.insert(origin[0], sites).is_none());
            }
            continue;
        }

        let target = if slot == "caller" {
            "to the caller".to_owned()
        } else {
            format!("into {to}")
        };
        let read = format!("A slice of the String that {call} refers to goes {target}.");
        assert_eq!(
            sliced,
            text.starts_with(&converted)
                || text == read
                || text == returned
                || text.starts_with(&passed)
        );
        if text.starts_with(&passed) {
            assert!(slot.starts_with('f'));
            assert!(mark.attribute("data-rv-var").unwrap().starts_with('f'));
            assert!(d.pieces.len() >= 3);
        }
        if text == returned {
            assert_eq!(slot, "caller");
        }
        if text == read {
            let input = mark.attribute("data-rv-var").unwrap();
            assert!(string_inputs.contains(input));
            assert!(slot == "caller" || slot.starts_with('f') || returns.slices.contains(slot));
        }
        let through = text
            .strip_prefix(&format!("{to} is assigned a slice of the String that "))
            .and_then(|s| s.split_once(" refers to."));
        if let Some((receiver, _)) = through {
            assert!(matches!(
                call.strip_suffix("()").unwrap_or(call).rsplit("::").next(),
                Some("as_str" | "r#as_str")
            ));
            assert!(returns.slices.contains(slot));
            assert_eq!(d.pieces.len(), 3);
            assert!(group.children().any(|arrow| {
                let from = arrow.attribute("data-rv-var").unwrap_or("");
                let shared = match arrow.attribute("data-rv-event") {
                    Some("copy") => string_inputs.contains(from),
                    Some("borrow") => {
                        mutable_strings.contains(from)
                            && !exclusive_issues.contains(&caption(arrow, source).pieces[0][0])
                    }
                    _ => false,
                };
                shared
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
                assert!(returns.slices.contains(slot));
                returns.via_string.insert(d.pieces[0][0]);
            } else if string_inputs.contains(slot) {
                returns.via_string.insert(d.pieces[0][0]);
            }
            let kept = if tail.is_empty() {
                None
            } else {
                Some(
                    tail.strip_prefix(&format!(
                        "{} {to} ",
                        loans::using(source, call, d.pieces[0][0])
                    ))
                    .and_then(|s| {
                        s.strip_prefix("keeps ").or_else(|| {
                            let names = s.strip_prefix("may keep ")?;
                            assert!(returns.optional.insert(d.pieces[0][0]));
                            Some(names)
                        })
                    })
                    .and_then(|s| s.strip_suffix(" borrowed."))
                    .unwrap()
                    .to_owned(),
                )
            };
            returns.link(
                mark.attribute("data-rv-var").unwrap(),
                d.pieces[0][0],
                call,
                kept,
            );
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
            returns.link(
                mark.attribute("data-rv-var").unwrap(),
                d.pieces[0][0],
                call,
                Some(owner.to_owned()),
            );
        }
    }
    returns.inputs(group, source, &places);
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
                    binding: None,
                    issue: None,
                };
                assert!(suppliers
                    .entry((to, visit))
                    .or_default()
                    .insert(at, supply)
                    .is_none());
            }
        }
    }
    for loans::paired::Pair {
        sender,
        receiver,
        issue,
    } in loans::paired::read(group, source, &places)
    {
        let from = sender.attribute("data-rv-var").unwrap();
        let to = receiver.attribute("data-rv-var").unwrap();
        assert!(visits(sender).eq(visits(receiver)));
        let y = number(receiver.first_element_child().unwrap(), "cy");
        let at = number(sender.first_element_child().unwrap(), "cy");
        // paired::read has proved the order, even on a single track.
        for visit in visits(receiver) {
            let supply = loans::Supply {
                at,
                from: places.base(from),
                issue: issue.map(|(token, _)| token),
                binding: None,
            };
            assert!(suppliers
                .entry((to, visit))
                .or_default()
                .insert(y, supply)
                .is_none());
        }
        if let Some((token, exclusive)) = issue {
            if exclusive {
                exclusive_issues.insert(token);
            }
            for col in places.affected(from) {
                issues.entry(col).or_default().push(token);
            }
        }
    }
    let mut loans = loans::Loans {
        arms: loans::Arms::read(group, source),
        issues,
        exclusive: exclusive_issues,
        suppliers,
        returns,
        types: BTreeMap::new(),
    };
    let mut headers = loans::Headers::new();
    let mut copies = BTreeSet::new();
    // A named local asks rustc to supply the value. A wildcard
    // could inspect the place without ever copying its contents.
    let mut fresh = String::from("__rv_copy");
    while source.text.contains(&fresh) {
        fresh.push('_');
    }
    let load = format!("let {fresh} = *");
    let transfers = positions::check(group, source, &places);
    let mut visible_names = BTreeSet::new();
    let mut visible_fields = BTreeSet::new();
    let mut winners = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    let mut forks = BTreeMap::<(&str, usize), Vec<u64>>::new();
    let mut paths = BTreeMap::new();
    let mut bounds = BTreeMap::new();
    let mut joins = Vec::new();
    let mut tested = BTreeMap::<&str, Tested>::new();
    let mut subjects = BTreeMap::<&str, dates::results::Column>::new();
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
            } else if subjects
                .get_mut(slot)
                .is_some_and(|s| s.upper(site, ways, y, circles.len()))
            {
                // This ring has two separate closes in Rust 2024.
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
        let mut details = caption(mark, source);
        let transfer = dates::inspect(mark, source, &details, &transfers, &places);
        if matches!(kind, "connector" | "rail")
            && mark
                .children()
                .any(|p| p.attribute("stroke-dasharray") == Some("0 7"))
        {
            // The spelling belongs to the whole piece. Check it
            // separately from the alternatives for its occupant.
            let note = details.items.pop().unwrap();
            let id = note.fact["Spelling"].as_u64().unwrap();
            let root = places.fields.get(slot).map_or(slot, |field| field.root);
            assert_eq!(root, format!("v{}-{id}", f.owner));
            let &[p] = note.pieces.as_slice() else {
                panic!("missing name")
            };
            let &(_, label, token, _, _, _) = headers.get(root).expect("no header for dotted line");
            assert_eq!(details.pieces[p - 1], [token]);
            assert_eq!(label, name.split('.').next().unwrap());
            let base = label.trim_end_matches(|c| ('₀'..='₉').contains(&c));
            assert_eq!(note.text, format!("Here {base} means another variable."));
        }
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
                let sentence = &details.items[0].text;
                let field = places.selected.get(&left);
                if let Some((key, target)) = field {
                    assert_eq!(details.pieces[2..], [key.clone()]);
                    assert_eq!(sentence, &format!("The {word} expression finishes before Rust assigns to {target}. Its result has a column of its own."));
                    let mut transfers = group.children().filter(|m| {
                        m.attribute("data-rv-kind") == Some("arrow")
                            && m.attribute("data-rv-var") == Some(slot)
                    });
                    let arrow = transfers.next().expect("missing transfer to field");
                    assert!(transfers.next().is_none());
                    assert!(matches!(
                        arrow.attribute("data-rv-event"),
                        Some("copy" | "move")
                    ));
                    let to = arrow.attribute("data-rv-to").unwrap();
                    let label = arrow.attribute("data-rv-to-label").unwrap();
                    assert!(places.fields.get(to).map_or_else(
                        || target.starts_with(&format!("{label}.")),
                        |_| target == label
                    ));
                    assert_eq!(caption(arrow, source).pieces, details.pieces);
                    continue;
                }
                for site in &details.pieces[2..] {
                    let [token] = site[..] else {
                        panic!("split inner assignment name")
                    };
                    assert_eq!(
                        source.token(left).trim_start_matches("r#"),
                        source.token(token).trim_start_matches("r#")
                    );
                }
                if sentence.starts_with(&format!("The {word} expression finishes ")) {
                    assert_eq!(details.pieces.len(), 2);
                    let arrow = group
                        .children()
                        .find(|m| {
                            m.attribute("data-rv-kind") == Some("arrow")
                                && m.attribute("data-rv-var") == Some(slot)
                                && matches!(m.attribute("data-rv-event"), Some("copy" | "move"))
                        })
                        .expect("result without a store");
                    let pointer = arrow.attribute("data-rv-to-label").unwrap();
                    assert!(group.children().any(|m| {
                        m.attribute("data-rv-kind") == Some("header")
                            && m.attribute("data-rv-label") == Some(pointer)
                            && m.attribute("data-tooltip-text")
                                .is_some_and(|s| s.starts_with(&format!("{pointer}: &mut ")))
                    }));
                    assert_eq!(caption(arrow, source).pieces[..2], details.pieces);
                    assert_eq!(sentence, &format!(
                        "The {word} expression finishes before Rust writes through {pointer}. Its result has a column of its own."
                    ));
                } else {
                    assert_eq!(
                        details.items[0].text.contains("can still have a value"),
                        details.pieces.len() == 2
                    );
                    assert!(details.items[0].text.ends_with(&format!(
                        "the result of the {word} expression has a column of its own."
                    )));
                }
            }
            "header" => {
                assert_eq!((a, b), (f.heading.first, f.heading.first));
                let [token] = details.pieces[0][..] else {
                    panic!("declaration on several rows")
                };
                if let Some((ty, column)) = dates::results::header(source, token, name, &details) {
                    assert!(!places.fields.contains_key(slot));
                    assert!(subjects.insert(slot, column).is_none());
                    assert!(loans.types.insert(slot, ty.to_owned()).is_none());
                    assert!(headers
                        .insert(slot, (a, name, token, false, false, false))
                        .is_none());
                    continue;
                }
                assert_ne!(
                    source.token(token),
                    "&",
                    "no column for an address operator"
                );
                let reference = details.items[0].text.starts_with(&format!("{name}: &"));
                let pointer = details.items[0].text.starts_with(&format!("{name}: &mut "));
                if !places.fields.contains_key(slot) {
                    let title = &details.items[0].text;
                    let ty = title
                        .strip_prefix(&format!("{name}: "))
                        .unwrap()
                        .split_once(", which can be ")
                        .unwrap()
                        .0;
                    assert!(loans.types.insert(slot, ty.to_owned()).is_none());
                }
                if reference {
                    let title = &details.items[0].text;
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
                if let Some(s) = subjects.get_mut(slot) {
                    s.dot(&details, mask(mark, "data-rv-ways"), y, triangle || hollow)
                }
                if let Some(t) = tested.get_mut(slot) {
                    assert!(!hollow && details.items.len() == 1);
                    t.dot(
                        &details.items[0].fact,
                        mask(mark, "data-rv-ways"),
                        y,
                        triangle,
                    );
                }
                let mixed = mark
                    .attribute("data-rv-drop-mixed")
                    .map_or(0, |_| mask(mark, "data-rv-drop-mixed"));
                if mixed != 0 {
                    assert!(mark.has_attribute("data-rv-ways") && hollow)
                }
                if mark.has_attribute("data-rv-ways") {
                    assert_eq!(triangle || hollow, mark.has_attribute("data-rv-drop-ways"));
                    if triangle || hollow {
                        let support = mask(mark, "data-rv-ways");
                        let drops = mask(mark, "data-rv-drop-ways");
                        assert_eq!(drops & support, drops);
                        assert_eq!(mixed & drops, mixed);
                        assert_eq!(drops == support && mixed == 0, triangle);
                        let departure = if subjects.contains_key(slot) {
                            "The temporary"
                        } else {
                            name
                        };
                        if triangle {
                            for item in &details.items {
                                if item.fact["End"].is_number() || item.fact["Prior"].is_number() {
                                    let clause = item
                                        .text
                                        .strip_prefix(&format!("{departure} goes out of scope. "))
                                        .unwrap_or(&item.text);
                                    if clause.starts_with("Rust drops ")
                                        || clause.starts_with("Rust either drops ")
                                    {
                                        variants::disposal(name, clause, false);
                                    }
                                }
                            }
                        }
                        if hollow {
                            let text = mark.attribute("data-tooltip-text").unwrap();
                            if !text.contains("If ") {
                                // A product can have a different nonempty balance
                                // on different visits. A hollow notch excludes
                                // every unconditional charge in its own clause.
                                let mut due = details.items.iter().filter(|i| {
                                    i.fact["End"].is_number() || i.fact["Prior"].is_number()
                                });
                                let item = due.next().expect("no destruction clause");
                                assert!(due.next().is_none());
                                let root = name.split('.').next().unwrap();
                                let tail = if item.fact["End"].is_number() {
                                    item.text
                                        .strip_prefix(&format!(
                                            "{} goes out of scope. ",
                                            if subjects.contains_key(slot) {
                                                departure
                                            } else {
                                                root
                                            }
                                        ))
                                        .unwrap()
                                } else {
                                    &item.text
                                };
                                if tail.contains(" (") || tail.contains("whole value of ") {
                                    variants::disposal(root, tail, true);
                                } else {
                                    assert_eq!(mixed, 0);
                                    let mut fields = BTreeSet::new();
                                    for group in tail.trim_end_matches('.').split(". ") {
                                        let what = group
                                            .strip_suffix(" may be dropped here")
                                            .expect("unconditional destruction on some visits");
                                        let what = if item.fact["Prior"].is_number() {
                                            what.strip_prefix("The old value of ")
                                                .or_else(|| what.strip_prefix("The old values of "))
                                                .expect("replacement without an old value")
                                        } else {
                                            what
                                        };
                                        for member in
                                            what.split(", ").flat_map(|g| g.split(" and "))
                                        {
                                            let member =
                                                member.strip_prefix("and ").unwrap_or(member);
                                            assert!(
                                                member.starts_with(&format!("{root}."))
                                                    && fields.insert(member)
                                            );
                                        }
                                    }
                                    assert!(!fields.is_empty());
                                }
                            }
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
                    format!(
                        "{} comes into scope after the ; on L{b}.",
                        name.split('.').next().unwrap()
                    )
                );
            }
            "line" => {
                let &(heading, label, token, reference, pointer, _) =
                    headers.get(slot).expect("stroke with no binding");
                let field = places.fields.get(slot);
                let mut spelling = source.token(token);
                assert!(
                    !subjects.contains_key(slot) && spelling != "&",
                    "no edit names an anonymous subject"
                );
                if let Some(part) = field {
                    assert_eq!(details.pieces[1], [part.base]);
                    assert_eq!(details.pieces[2], part.member);
                    spelling.push('.');
                    spelling.push_str(&source.selectors(part.base, &part.member, part.name));
                }
                let prefix = if field.is_some() { 3 } else { 1 };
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
                let other = if (sentence.contains(" here ") || sentence.contains("Here "))
                    && sentence.contains(" means ")
                {
                    // A shadowing name can already have been cited
                    // as the source of a field heading.
                    let shadow = field
                        .and_then(|f| {
                            (f.member.len() == 1
                                && source.occurrence(f.base, Some(f.member[0])) != f.base)
                                .then_some(f.member[0])
                        })
                        .filter(|&by| {
                            headers.values().any(|h| {
                                h.2 == by && sentence.contains(&format!(" means {}.", h.1))
                            })
                        });
                    let by = shadow.unwrap_or_else(|| {
                        let [by] = details.pieces[prefix][..] else {
                            panic!("long shadow link")
                        };
                        by
                    });
                    assert!(token < by);
                    Some(by)
                } else {
                    None
                };
                let loss_links = prefix
                    + 3
                    + usize::from(other.is_some())
                    + usize::from(
                        details
                            .pieces
                            .get(prefix + 1 + usize::from(other.is_some()))
                            .is_some_and(|p| places.selected.contains_key(&p[0])),
                    );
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
                    &places,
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
                        partial: !question.missing.is_empty(),
                        exclusive,
                        may_be_empty: question.may_be_empty,
                        may_have_moved: details.items[0]
                            .text
                            .split(". ")
                            .any(|s| s.starts_with(&format!("{name} may have moved on L")))
                            && visits(mark).count() > 1,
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
                    if let Some(field) = field {
                        assert!(visible_fields.insert((byte, token, field.name)));
                    } else {
                        assert!(visible_names.insert((byte, token)));
                    }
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
    dates::borrowed(group, source, &headers, &paths, &bounds);
    dates::results::check(group, source, &headers, subjects, &paths, &bounds, &joins);
    for test in tested.into_values() {
        test.verify(&bounds, &paths);
    }
    // A new destination can show *all* the legs with just a join.
    // Its first dot on a visit belongs to exactly one alternative.
    // An older occupant precedes this choice, so its first dot also
    // occurs on visits taking every other arm of this choice.
    // The declaration installs the whole family. The first
    // operation on a member can occur after a join, or occur
    // on just one incoming leg. Its lifetime still starts at
    // that same receipt on every leg.
    let mut new = BTreeMap::new();
    let mut joined = BTreeSet::new();
    for (site, slot, ways, end, count) in joins {
        assert!(joined.insert((site, slot)));
        let pair = bounds.get(&site);
        if let Some(&(_, b)) = pair {
            assert_eq!(end, b);
        }
        if slot == "control" {
            assert_eq!(count, 2);
            continue;
        }
        if count == 1 {
            assert_eq!(
                *new.entry(site).or_insert(places.base(slot)),
                places.base(slot)
            );
        }
        let arms = &paths[&site];
        for bit in (0..64).map(|i| 1_u64 << i).filter(|p| ways & p != 0) {
            let &(support, first) = dots[places.base(slot)]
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
    // The intervals of a child and its owner may start at
    // different heights and be painted in either order.
    for (byte, token, field) in visible_fields {
        assert!(
            visible_names.contains(&(byte, token)),
            "at {byte} field {field} has no visible owner at {token:?}"
        );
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
                    "ways" => Notice::TooManyBranches,
                    _ => Notice::TooLong,
                })
            }
            Decision::Outside => match f.notice {
                Some(Notice::Field(why)) => {
                    match why {
                        FieldLimit::Pattern => assert!(normalized[f.heading.end..].contains('{')),
                        // The definition can be earlier in the file.
                        FieldLimit::Reference => assert!(normalized.contains("struct")),
                        _ => assert!(normalized[f.heading.end..].contains('.')),
                    }
                    Some(Notice::Field(why))
                }
                Some(
                    kind @ (Notice::EarlyReturn
                    | Notice::Loop
                    | Notice::Generic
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
                    | Notice::StringComparison
                    | Notice::NotPosition
                    | Notice::TestChoice
                    | Notice::CalculationChoice
                    | Notice::AssignmentValue),
                ) => {
                    assert!(f.notice_site.is_some());
                    Some(kind)
                }
                Some(
                    kind @ (Notice::ReceiverChoice
                    | Notice::IndexChoice
                    | Notice::IndexedChoice
                    | Notice::FieldChoice),
                ) => {
                    let site = f.notice_site.as_ref().expect("missing choice");
                    let choice = &normalized[site.start..site.end];
                    assert!(choice.contains("if") || choice.contains("match"));
                    Some(kind)
                }
                Some(
                    kind @ (Notice::IfArgument
                    | Notice::MatchArgument
                    | Notice::IfWithReference
                    | Notice::MatchWithReference),
                ) => {
                    let site = f.notice_site.as_ref().expect("missing choice");
                    let keyword = if matches!(kind, Notice::IfArgument | Notice::IfWithReference) {
                        "if"
                    } else {
                        "match"
                    };
                    assert!(normalized[site.start..site.end].contains(keyword));
                    // An operand can also appear between brackets.
                    assert!(normalized[f.heading.end..site.start].contains(['(', '[']));
                    Some(kind)
                }
                Some(Notice::PatternBinding) => {
                    use syn::parse::Parser;
                    let site = f.notice_site.as_ref().expect("missing name");
                    let _ = syn::Pat::parse_multi_with_leading_vert
                        .parse_str(&normalized[site.start..site.end])
                        .expect("missing pattern");
                    let tail = &normalized[f.heading.end..];
                    assert!(
                        tail.contains("match") || (tail.contains("if") && tail.contains("let"))
                    );
                    Some(Notice::PatternBinding)
                }
                Some(Notice::PatternFields) => {
                    use syn::parse::Parser;
                    let site = f.notice_site.as_ref().expect("missing test on a field");
                    let pat = syn::Pat::parse_multi_with_leading_vert
                        .parse_str(&normalized[site.start..site.end])
                        .expect("missing field pattern");
                    fn ungroup(mut p: &syn::Pat) -> &syn::Pat {
                        while let syn::Pat::Paren(g) = p {
                            p = &g.pat;
                        }
                        p
                    }
                    assert!(matches!(
                        ungroup(&pat),
                        syn::Pat::Struct(_) | syn::Pat::TupleStruct(_)
                    ));
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains("match") || tail.contains("let"));
                    assert!(tail.contains('(') || tail.contains('{'));
                    Some(Notice::PatternFields)
                }
                Some(Notice::ReassignedReference) => {
                    let at = f.notice_site.as_ref().expect("missing assignment site");
                    let text = &normalized[at.start..at.end];
                    let mut expr: syn::Expr = syn::parse_str(text).expect("assignment");
                    while let syn::Expr::Paren(p) = expr {
                        expr = *p.expr;
                    }
                    assert!(matches!(expr, syn::Expr::Assign(_)), "{text}");
                    Some(Notice::ReassignedReference)
                }
                Some(Notice::BlockAssignment) => {
                    assert!(normalized[f.heading.end..].contains('='));
                    Some(Notice::BlockAssignment)
                }
                Some(Notice::ResultPlace) => {
                    assert!(normalized[f.heading.end..].contains('*'));
                    Some(Notice::ResultPlace)
                }
                Some(Notice::MutableSupplier) => {
                    assert!(normalized[f.heading.end..].contains('('));
                    Some(Notice::MutableSupplier)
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
            Notice::Field(FieldLimit::Pattern) => "a pattern names a struct or a variant",
            Notice::Field(FieldLimit::Update) => "an update takes fields from another value",
            Notice::Field(FieldLimit::Reference) => "a struct has a reference field",
            Notice::Field(FieldLimit::Through) => {
                "a field needs a dereference other than through one reference variable"
            }
            Notice::Field(FieldLimit::Temporary) => "a field belongs to a temporary",
            Notice::Field(FieldLimit::Packed) => "a field belongs to a packed struct",
            Notice::Field(FieldLimit::Base) => {
                "a field access doesn’t start from a local variable by name"
            }
            Notice::EarlyReturn => "this version shows `return` only at the end of the function",
            Notice::Loop => "this version doesn’t show loops",
            Notice::Generic => "this version doesn’t show functions with type or const parameters",
            Notice::Destructure => "a `let` statement uses a destructuring pattern",
            Notice::And => "this version doesn’t show `&&`",
            Notice::Or => "this version doesn’t show `||`",
            Notice::IfWildcard => "this version doesn’t show `if let _`",
            Notice::Guard => "a `match` arm has a guard",
            Notice::PatternOr => "a name is bound inside a `|` pattern",
            Notice::PatternRange => {
                "a range pattern has a bound other than an integer or character literal"
            }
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
            Notice::ReceiverChoice => {
                "the expression before the dot in a method call contains an `if` or `match`"
            }
            Notice::IndexChoice => {
                "an `if` or `match` occurs inside the brackets of an index or slice"
            }
            Notice::IndexedChoice => {
                "the expression before the brackets contains an `if` or `match`"
            }
            Notice::FieldChoice => "a field value contains an `if` or `match`",
            Notice::UnitArgument => "an `if` or `match` supplies `()` as an argument",
            Notice::FormatArgument => {
                "this version shows only variables, fields and some calls as formatting arguments"
            }
            Notice::VectorRepeat => "this version doesn’t show `vec![value; count]`",
            Notice::Unreachable => "this version doesn’t show `unreachable!`",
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
            Notice::PatternBinding => "this version doesn’t show a name bound this way",
            Notice::PatternFields => "this version doesn’t show a test on a field in a pattern",
            Notice::BlockAssignment => "an assignment has a block on the right",
            Notice::Impl if names.len() == 1 => "it belongs to a trait implementation",
            Notice::Impl => "each belongs to a trait implementation",
            Notice::ResultPlace => {
                "this version can’t tell which value a returned reference points to"
            }
            Notice::MutableSupplier => {
                "a call returns a reference tied to a borrow through a mutable reference"
            }
            Notice::ReassignedReference => {
                "an argument reassigns a reference used earlier in the same call"
            }
            Notice::MutableBlock => "a block gives a mutable reference",
            Notice::DropCall if names.len() == 1 => "it calls `drop`",
            Notice::DropCall => "each calls `drop`",
            Notice::VectorElements if names.len() == 1 => "it uses `vec!` with elements",
            Notice::VectorElements => "each uses `vec!` with elements",
            Notice::Repeated | Notice::DropHint => panic!("single-file 2024 example"),
            Notice::Substitution => "some characters in this file can’t be shown exactly",
            Notice::Crowded => "too much happens on one line",
            Notice::TooLong if names.len() == 1 => "it’s too long",
            Notice::TooLong => "they’re too long",
            Notice::TooManyBranches if names.len() == 1 => "it has too many branches",
            Notice::TooManyBranches => "they have too many branches",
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
