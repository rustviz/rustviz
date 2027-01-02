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
    pub borrowed_mutably: bool,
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

struct Conflict {
    code: &'static str,
    issued: Bytes,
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
    moved_pointer: bool,
    transfer: Option<Bytes>,
    // A rejected use can impose additional constraints even if
    // checking initialization already fails.
    path: Vec<Bytes>,
}

fn covers(span: &serde_json::Value, at: &Bytes) -> bool {
    let n = |k: &str| span[k].as_u64().unwrap() as usize;
    n("byte_start") <= at.start && n("byte_end") >= at.end
}

// A leading separator finishes a unit tail. Every test gets a fresh
// copy of the complete program. A discarded reference expression
// exercises an actual by-value use, unlike a wildcard assignment.
impl Question<'_> {
    fn check(&self, source: &Source<'_>, offset: usize, op: &str) {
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
        edit.insert_str(offset, &stmt);
        let start = offset + 2 + op.len();
        let inserted = start..start + name.len();
        let errors = diagnostics(&edit).unwrap();
        let context =
            || format!("at byte {offset}, {stmt}expected allowed={allowed}, got {errors:?}");
        assert_eq!(errors.is_empty(), allowed, "{}", context());
        let mut expired = false;
        let mut spent = false;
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
            if (self.invalid.is_some() || self.moved_pointer)
                && matches!(
                    code,
                    "E0505" | "E0506" | "E0597" | "E0502" | "E0499" | "E0503"
                )
            {
                let later = spans.iter().any(|s| {
                    s["is_primary"] == false
                        && covers(s, &inserted)
                        && s["label"]
                            .as_str()
                            .is_some_and(|label| label.contains("later used"))
                });
                // Extending a chain can produce a separate error for
                // each conflicting base. Each must identify the added
                // use and a borrow on this very path. Also require the
                // precise first pair claimed, with its diagnostic code.
                let end = code == "E0597";
                let matches_issue = |at: &Bytes| if end { primary(at) } else { secondary(at) };
                let issued = self
                    .path
                    .iter()
                    .find(|b| matches_issue(b))
                    .unwrap_or_else(|| panic!("{}", context()));
                assert!(later, "{}", context());
                if self.invalid.as_ref().is_some_and(|c| {
                    c.code == code
                        && matches_issue(&c.issued)
                        && spans.iter().any(|s| {
                            s["is_primary"] == !end
                                // Rustc may underline only the place. Check
                                // the date independently against the syntax.
                                && covers(s, &c.lost)
                        })
                }) {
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
                                    "E0499" => label.contains("second mutable borrow"),
                                    "E0503" => label.contains("use of borrowed"),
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
                if let Some(site) = self.transfer.as_ref().filter(|_| code == "E0382") {
                    if !secondary(site) {
                        assert!(
                            spans.iter().any(|s| s["is_primary"] == false
                                && s["label"]
                                    .as_str()
                                    .is_some_and(|l| l.ends_with("moved due to this method call"))),
                            "{}",
                            context()
                        );
                        dates::braced(source, site, offset, &stmt, &inserted, &errors);
                    }
                }
                match code {
                    "E0382" if self.moved_pointer => spent = true,
                    "E0381" | "E0382"
                        if !self.read && self.invalid.is_none() && !self.moved_pointer => {}
                    "E0596" if mutable && self.fixed && !pointed => {}
                    "E0499" if mutable && self.active.iter().any(secondary) => {
                        loan = true;
                    }
                    "E0503"
                        if !self.read
                            && pointed
                            && !op.contains('&')
                            && self.active.iter().any(secondary) =>
                    {
                        loan = true;
                    }
                    "E0502" if (mutable || !self.read) && self.active.iter().any(secondary) => {
                        loan = true;
                    }
                    _ => panic!("{}", context()),
                }
            }
        }
        assert_eq!(spent, self.moved_pointer, "{}", context());
        assert_eq!(expired, self.invalid.is_some(), "{}", context());
        if (mutable && (!self.fixed || pointed) || !self.read) && !self.active.is_empty() {
            assert!(loan, "{}", context());
        }
    }
}

fn figure(group: Node<'_, '_>, f: &Function, source: &Source<'_>, oracle: bool, r: &mut Report) {
    // The diagram paints lines first. Recover possible issues for
    // the subject of each line independently of the text on it.
    let mut issues: BTreeMap<_, Vec<[usize; 3]>> = BTreeMap::new();
    let mut exclusive_issues = BTreeSet::new();
    // Follow only transfers that install a reference. Its supplying
    // transfer is unique even when the same slot has several outgoing
    // transfers, or the source has already closed.
    let mut suppliers = BTreeMap::new();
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
    let mut stars = BTreeSet::new();
    for dot in group.children().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot") && n.children().any(|m| m.has_tag_name("path"))
    }) {
        let slot = dot.attribute("data-rv-var").unwrap();
        assert!(pointers.contains(slot));
        let d = caption(dot, source);
        let id = d.items[0].fact["Event"].as_u64().unwrap();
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
        if pointers.contains(to)
            && !evidence.items[0].fact["Event"]
                .as_u64()
                .is_some_and(|id| stars.contains(&(to, id)))
        {
            assert!(suppliers
                .insert(to, (from, (event == "borrow").then_some(site)))
                .is_none());
        }
        if event != "borrow" {
            continue;
        }
        let shaft = mark
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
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
        assert!(suppliers
            .insert(to, (from, loan.then_some(key[0])))
            .is_none());
        if loan {
            exclusive_issues.insert(key[0]);
            issues.entry(from).or_default().push(key[0]);
        }
    }
    assert!(arrivals.is_empty(), "receipt without a transfer");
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
    for mark in group.children().filter(|c| c.has_tag_name("g")) {
        let kind = mark.attribute("data-rv-kind").unwrap();
        let slot = mark.attribute("data-rv-var").unwrap();
        let name = mark.attribute("data-rv-label").unwrap();
        // A line without an insertion answer can have full ink if its
        // state is known there. The history decides that, so the
        // plugin checks it. An unfinished let is never one of them.
        let settled = kind == "connector" && !mark.has_attribute("opacity");
        if matches!(kind, "scope" | "connector") && !settled {
            assert_eq!(mark.attribute("opacity"), Some("0.32"));
        } else {
            assert!(!mark.has_attribute("opacity"));
        }
        assert_eq!(
            mark.has_attribute("data-rv-state"),
            kind == "line" || settled
        );
        if settled {
            // The endpoint was measured in positions::check.
            let row = number(mark, "data-rv-line-end");
            let unfinished = group.children().any(|m| {
                m.attribute("data-rv-kind") == Some("scope")
                    && m.attribute("data-rv-var") == Some(slot)
                    && m.attribute("data-rv-line-end")
                        .is_some_and(|last| row < last.parse().unwrap())
            });
            assert!(!unfinished, "full ink for {name} on L{row}");
        }
        if matches!(kind, "line" | "scope" | "connector") {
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
        if kind == "temporary" {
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
            "header" => {
                assert_eq!((a, b), (f.heading.first, f.heading.first));
                let [token] = details.pieces[0][..] else {
                    panic!("declaration on several rows")
                };
                let reference = details.items[0].text.starts_with(&format!("{name}: &"));
                let pointer = details.items[0].text.starts_with(&format!("{name}: &mut "));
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
            "build" => {
                let digits = name.strip_prefix('◇').unwrap();
                assert!(digits.parse::<usize>().unwrap() > 0);
                assert!(mark
                    .children()
                    .any(|n| n.has_tag_name("text") && n.text() == Some(digits)));
                assert!(mark.children().any(|n| n.has_tag_name("polygon")));
            }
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
                let &(heading, label, token, reference, pointer, fixed) =
                    headers.get(slot).expect("stroke with no binding");
                let spelling = source.token(token);
                assert_eq!(details.pieces[0], [token]);
                let mut details = details;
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
                        details.pieces.pop();
                    }
                    Some(source.bytes(mark).end)
                } else {
                    None
                };
                let mut active = vec![];
                let mut invalid = None;
                let moved_pointer = pointer
                    && sentence.starts_with(&format!("{label} moved on L"))
                    && details.pieces.len() == 1;
                let mut path = vec![];
                if reference {
                    let mut seen = BTreeSet::new();
                    let mut holder = slot;
                    while let Some(&(from, origin)) = suppliers.get(holder) {
                        assert!(seen.insert(holder));
                        if let Some(at) = origin {
                            path.push(source.bytes(at));
                        }
                        holder = from;
                    }
                }
                let active_mut = sentence.contains(" is borrowed mutably by ")
                    || sentence.contains(" is still borrowed mutably through ");
                if sentence.contains(" is borrowed immutably by ")
                    || sentence.contains(" has reserved a mutable borrow of ")
                    || active_mut
                {
                    assert!(details.pieces.len() >= 2);
                    active = issues[slot].iter().map(|&p| source.bytes(p)).collect();
                    assert!(!active.is_empty());
                } else if moved_pointer {
                    assert!(sentence.contains(&format!(", so you can’t use {label}")));
                    assert_eq!(
                        mark.attribute("data-rv-state"),
                        Some("full_privilege_uninit")
                    );
                } else if reference && sentence.contains(", so you can’t use ") {
                    let [.., issue, loss] = details.pieces.as_slice() else {
                        panic!("no conflict")
                    };
                    let was_mutable = exclusive_issues.contains(&issue[0]);
                    let code = if sentence.contains(" moved on L") {
                        "E0505"
                    } else if sentence.contains(" was updated on L") && was_mutable {
                        "E0503"
                    } else if sentence.contains(" was reassigned on L")
                        || sentence.contains(" was updated on L")
                    {
                        "E0506"
                    } else if sentence.contains(" was read on L") {
                        assert!(was_mutable);
                        "E0503"
                    } else if sentence.contains(" was borrowed mutably on L") {
                        if was_mutable {
                            "E0499"
                        } else {
                            "E0502"
                        }
                    } else if sentence.contains(" was borrowed immutably on L")
                        || sentence.contains(" was borrowed immutably by the call that ended on L")
                        || sentence.contains(" was borrowed mutably once ")
                            && sentence.contains("’s arguments were ready, on L")
                    {
                        "E0502"
                    } else {
                        assert!(sentence.contains(" went out of scope on L"));
                        "E0597"
                    };
                    assert_eq!(details.pieces.len(), loss_links);
                    let issued = source.bytes(issue[0]);
                    assert!(path.contains(&issued), "{name} {sentence}");
                    invalid = Some(Conflict {
                        code,
                        issued,
                        lost: source.bytes(loss[0]),
                    });
                } else if pointer && sentence.contains(" is a mutable reference to ") {
                    // A parameter links to itself, a local has an origin.
                    assert!(matches!(details.pieces.len(), 1 | 2));
                    assert!(sentence.ends_with(&format!("You can read or write through {label}.")));
                } else if reference && sentence.contains(" is an immutable reference to ") {
                    assert!(matches!(details.pieces.len(), 1 | 2));
                } else {
                    assert_eq!(details.pieces.len(), 1 + usize::from(other.is_some()));
                }
                assert_eq!(label, name);
                assert!(a >= heading);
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
                    path,
                    moved_pointer,
                    transfer,
                };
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
                        borrowed_mutably: active_mut,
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
                                || moved_pointer
                                || !question.active.is_empty()
                                || question.invalid.is_some())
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
            Notice::If if names.len() == 1 => "it has an `if`",
            Notice::If => "each has an `if`",
            Notice::Match if names.len() == 1 => "it has a `match`",
            Notice::Match => "each has a `match`",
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
