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
    pub borrowed_mutably: bool,
    pub borrowed_immutably: bool,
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

// Put a fresh identifier just before every possible directive in
// a test copy. It becomes an identifier token precisely outside
// strings, block comments and earlier line comments. Preserve
// line numbers so the probe below can still edit the full file.
fn directives(text: &str) -> BTreeMap<usize, usize> {
    use proc_macro2::{TokenStream, TokenTree};
    let mut result = BTreeMap::new();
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
            let Some((a, _)) = line[i + 2..].split_once(':') else {
                continue;
            };
            if a.trim() != "rustviz" {
                continue;
            }
            let name = format!("{prefix}{}", tags.len());
            tags.insert(name.clone(), (n + 1, i));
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
                        if let Some(&(n, i)) = tags.get(&id.to_string()) {
                            assert!(result.insert(n, i).is_none());
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    result
}

// Check every row, including blank rows and functions without a
// drawing. A compiler edit keeps the original directive comment.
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
        let directives = directives(text);
        let mut original = text.split('\n');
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
            let raw = original.next().expect("extra source line");
            let prefix = directives.get(&i).map_or(raw, |&end| &raw[..end]);
            assert_eq!(line, displayed(prefix), "source row {i}");
            visible.push(line);
        }
        assert!(original.next().is_none(), "truncated source");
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
    codes: BTreeSet<&'static str>,
    issued: Bytes,
    lost: Vec<Bytes>,
}

impl Conflict {
    fn read(phrase: &str, issued: Bytes, lost: Vec<Bytes>, mutable: bool, branching: bool) -> Self {
        assert!(!lost.is_empty());
        let possible = branching && phrase.contains(" may have ");
        let mut codes = BTreeSet::new();
        for (certain, alternative, code) in [
            (" moved on L", " moved on L", "E0505"),
            (" was reassigned on L", " been reassigned on L", "E0506"),
            (
                " was borrowed mutably on L",
                " been borrowed mutably on L",
                if mutable { "E0499" } else { "E0502" },
            ),
            (
                " went out of scope on L",
                " gone out of scope on L",
                "E0597",
            ),
            (
                " was updated on L",
                " been updated on L",
                if mutable { "E0503" } else { "E0506" },
            ),
            (" was read on L", " been read on L", "E0503"),
            (
                " was borrowed immutably on L",
                " been borrowed immutably on L",
                "E0502",
            ),
        ] {
            if phrase.contains(if possible { alternative } else { certain }) {
                if code == "E0503" {
                    assert!(mutable)
                }
                codes.insert(code);
            }
        }
        if phrase.contains(" mutably once its arguments were ready, on L") {
            assert!(!mutable && !branching);
            codes.insert("E0502");
        } else if phrase.contains("’s arguments were ready, on L") {
            assert!(!mutable);
            assert!(phrase.contains(if possible {
                " been borrowed mutably once "
            } else {
                " was borrowed mutably once "
            }));
            codes.insert("E0502");
        }
        assert!(!codes.is_empty(), "{phrase}");
        if !branching {
            assert_eq!((lost.len(), codes.len()), (1, 1));
        }
        Self {
            codes,
            issued,
            lost,
        }
    }
}

struct Question<'a> {
    spelling: &'a str,
    read: bool,
    exclusive: bool,
    fixed: bool,
    through: Option<bool>,
    active: Vec<Bytes>,
    // The same owner can be moved on the other leg. Reading
    // must meet the move, writing must meet both obstacles.
    spent: Option<Bytes>,
    invalid: Vec<Conflict>,
    moved_holder: bool,
    may_be_empty: bool,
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
        let mut expired = BTreeSet::new();
        let mut reasons = BTreeSet::new();
        let mut spent = false;
        let mut empty = false;
        let mut loan = false;
        let mut moved = false;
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
            if (!self.invalid.is_empty() || self.moved_holder)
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
                // Each error must connect a loan on this path to the added use.
                // Require every first conflict and every claimed reason, even
                // for two losses on one line or several bases of a reborrow.
                let end = code == "E0597";
                let matches_issue = |at: &Bytes| if end { primary(at) } else { secondary(at) };
                let issued = self
                    .path
                    .iter()
                    .find(|b| matches_issue(b))
                    .unwrap_or_else(|| panic!("{}", context()));
                assert!(later, "{}", context());
                let mut linked = false;
                for (anchor, c) in self
                    .invalid
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| matches_issue(&c.issued) && c.codes.contains(code))
                {
                    for (i, site) in c.lost.iter().enumerate() {
                        if if end { secondary(site) } else { primary(site) } {
                            expired.insert((anchor, i));
                            reasons.insert((anchor, code));
                            linked = true;
                        }
                    }
                }
                if !linked {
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
                match code {
                    "E0382" if self.moved_holder => spent = true,
                    "E0381" if self.may_be_empty && !self.read => empty = true,
                    "E0382" if self.spent.as_ref().is_some_and(secondary) => {
                        moved = true;
                    }
                    "E0381" | "E0382"
                        if !self.read
                            && self.invalid.is_empty()
                            && self.spent.is_none()
                            && !self.moved_holder => {}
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
        assert_eq!(spent, self.moved_holder, "{}", context());
        assert_eq!(empty, self.may_be_empty, "{}", context());
        assert_eq!(
            expired.len(),
            self.invalid.iter().map(|c| c.lost.len()).sum::<usize>(),
            "{}",
            context()
        );
        let required: BTreeSet<_> = self
            .invalid
            .iter()
            .enumerate()
            .flat_map(|(i, c)| c.codes.iter().map(move |&code| (i, code)))
            .collect();
        assert_eq!(reasons, required, "{}", context());
        if self.spent.is_some() {
            assert!(moved, "{}", context());
            assert_eq!(loan, mutable, "{}", context());
        } else if (mutable && (!self.fixed || pointed) || !self.read) && !self.active.is_empty() {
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
    // The diagram paints lines first. Recover possible issues for
    // the subject of each line independently of the text on it.
    let mut issues: BTreeMap<_, Vec<[usize; 3]>> = BTreeMap::new();
    let mut inputs = BTreeMap::<_, Vec<_>>::new();
    let mut containers = BTreeSet::new();
    let mut exclusive_issues = BTreeSet::new();
    let mask = |node: Node<'_, '_>, key: &str| {
        let set = u64::from_str_radix(node.attribute(key).unwrap(), 16).unwrap();
        assert_ne!(set, 0);
        set
    };
    // Each receipt has one supplier per visit. On the two
    // legs of a fresh choice those suppliers can differ.
    let visits = |node: Node<'_, '_>| {
        let bits = if node.has_attribute("data-rv-ways") {
            mask(node, "data-rv-ways")
        } else {
            1
        };
        (0..u64::BITS).filter(move |i| bits & (1u64 << i) != 0)
    };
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
        if !matches!(event, "borrow" | "move" | "copy" | "slice") {
            continue;
        }
        let from = mark.attribute("data-rv-var").unwrap();
        let to = mark.attribute("data-rv-to").unwrap();
        let evidence = caption(mark, source);
        let site = evidence.pieces[0][0];
        for visit in visits(mark) {
            inputs
                .entry((to, visit))
                .or_default()
                .push((from, site, event == "borrow"));
        }
        if pointers.contains(to)
            && !occurrence(&evidence).is_some_and(|id| stars.contains(&(to, id)))
        {
            for visit in visits(mark) {
                assert!(suppliers
                    .insert((to, visit), (from, (event == "borrow").then_some(site)))
                    .is_none());
            }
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
    let mut mutable_results = BTreeMap::new();
    let mut results = BTreeMap::new();
    let mut via_string = BTreeSet::new();
    // A subscript supplies a real method result, but it has no
    // written method name. Read the first range of the source link.
    let using = |call: &str, site: [usize; 3]| {
        if source.token(site).starts_with('[') {
            assert_eq!(call, "Index::index");
            " Using".to_owned()
        } else {
            format!(" By {call}’s signature, using")
        }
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
            let prefix = format!(
                "{to} is assigned the mutable reference that {call} returns. By {call}’s signature, using {to} keeps "
            );
            if let Some(rest) = text.strip_prefix(&prefix) {
                let owner = rest
                    .strip_suffix(" borrowed.")
                    .expect("owner of mutable loan");
                assert!(pointers.contains(slot));
                let [origin, _, operand] = d.pieces.as_slice() else {
                    panic!("missing mutable argument")
                };
                // A later use of the moved pointer can trigger both
                // E0382 and a conflict on the loan passed to the call.
                // Carry its site even across the result arrow.
                let function = mark.attribute("data-rv-var").unwrap();
                let mut inputs = group.children().filter(|arrow| {
                    arrow.attribute("data-rv-event") == Some("borrow")
                        && arrow.attribute("data-rv-to") == Some(function)
                });
                let arrow = inputs.next().expect("missing mutable borrow");
                assert!(inputs.next().is_none());
                assert_eq!(arrow.attribute("data-rv-label"), Some(owner));
                let base = arrow.attribute("data-rv-var").unwrap();
                let input = caption(arrow, source);
                let site = input.pieces[0][0];
                let arg = source.bytes(operand[0]);
                let used = source.bytes(site);
                assert!(exclusive_issues.contains(&site));
                assert_eq!(input.pieces.get(1), Some(origin));
                assert!(arg.start <= used.start && used.end <= arg.end);
                assert!(visits(mark).eq(visits(arrow)));
                for visit in visits(mark) {
                    assert!(suppliers
                        .insert((function, visit), (base, Some(site)))
                        .is_none());
                }
                assert!(mutable_results.insert(origin.clone(), site).is_none());
                assert!(results
                    .insert(origin.clone(), (call, Some(owner.to_owned())))
                    .is_none());
            }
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
                    tail.strip_prefix(&format!("{} {to} keeps ", using(call, d.pieces[0][0])))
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
        assert!(visits(sender).eq(visits(receiver)));
        for visit in visits(receiver) {
            assert!(suppliers
                .insert((to, visit), (from, loan.then_some(key[0])))
                .is_none());
        }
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
            let row = (0..source.baselines.len())
                .min_by_key(|&i| y.abs_diff(source.baselines[i]))
                .unwrap();
            let unfinished = group.children().any(|m| {
                m.attribute("data-rv-kind") == Some("scope")
                    && m.attribute("data-rv-var") == Some(slot)
                    && m.attribute("data-rv-line-end")
                        .is_some_and(|last| row + 1 < last.parse().unwrap())
            });
            assert!(!unfinished, "full ink for {name} on L{}", row + 1);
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
        if kind == "connector" {
            assert_eq!(mark.attribute("pointer-events"), Some("none"));
            assert!(mark
                .children()
                .all(|p| p.has_tag_name("polyline") && !p.has_attribute("class")));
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
                if !reference
                    && details.items[0]
                        .text
                        .split(", which ")
                        .next()
                        .unwrap()
                        .contains('&')
                {
                    containers.insert(slot);
                }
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
                if mark.has_attribute("data-rv-ways") {
                    let circle = mark.children().find(|n| n.has_tag_name("circle")).unwrap();
                    dots.entry(slot)
                        .or_default()
                        .push((mask(mark, "data-rv-ways"), number(circle, "cy")));
                }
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
                let mut active = vec![];
                let mut invalid = vec![];
                let moved_holder = (pointer || containers.contains(slot))
                    && (sentence.starts_with(&format!("{label} moved on L"))
                        || sentence.starts_with(&format!("{label} may have moved on L")));
                let may_be_empty =
                    reference && sentence.starts_with(&format!("{label} may have no value yet"));
                let mut path = vec![];
                if reference {
                    for visit in visits(mark) {
                        let mut seen = BTreeSet::new();
                        let mut holder = slot;
                        while let Some(&(from, origin)) = suppliers.get(&(holder, visit)) {
                            assert!(seen.insert(holder));
                            if let Some(at) = origin {
                                let site = source.bytes(at);
                                if !path.contains(&site) {
                                    path.push(site);
                                }
                            }
                            holder = from;
                        }
                    }
                }
                if containers.contains(slot) {
                    // A failed new use can extend the lifetime of an
                    // address supplied through several moves, even
                    // through a call like Box::new. Follow only arrows
                    // present on this visit up to the proposed edit.
                    for visit in visits(mark) {
                        let mut seen = BTreeSet::new();
                        let mut pending = vec![slot];
                        while let Some(dst) = pending.pop() {
                            if !seen.insert(dst) {
                                continue;
                            }
                            for &(from, site, borrowed) in
                                inputs.get(&(dst, visit)).into_iter().flatten()
                            {
                                if site[0] > a {
                                    continue;
                                }
                                if borrowed {
                                    path.push(source.bytes(site));
                                }
                                pending.push(from);
                            }
                        }
                    }
                }
                let mut spent = None;
                // A whole can keep an address alive without any
                // returned pointer. Only a signature claim owes the
                // link back to the call that supplied the result.
                let kept = |how: &str| {
                    let targets = [label.to_owned(), format!("what {label} points to")];
                    targets.iter().any(|target| {
                        ["keep", "keeps"].iter().any(|verb| {
                            sentence.contains(&format!(" {verb} {target} borrowed {how}"))
                        })
                    })
                };
                let requires_result = sentence.contains("’s signature, using ") && kept("mutably");
                let active_mut = sentence.contains(" is borrowed mutably by ")
                    || sentence.contains(" is still borrowed mutably through ")
                    || sentence.starts_with("Rust still needs the mutable borrow of ")
                    || kept("mutably");
                if sentence.contains(" may be borrowed immutably by ")
                    || sentence.contains(". On the other way ")
                {
                    assert_eq!(mask(mark, "data-rv-ways"), 3);
                    let both = sentence.contains(" may have moved on L");
                    assert_eq!(details.pieces.len(), 4 + usize::from(both));
                    assert_eq!(issues[slot], details.pieces[3]);
                    active.push(source.bytes(issues[slot][0]));
                    if both {
                        let [site] = details.pieces[4][..] else {
                            panic!("missing other leg")
                        };
                        assert_eq!(
                            source.token(site).trim_start_matches("r#"),
                            spelling.trim_start_matches("r#")
                        );
                        assert!(sentence.contains(&format!("L{},", site[0])));
                        spent = Some(source.bytes(site));
                    }
                } else if sentence.contains(" is borrowed immutably by ")
                    || kept("immutably")
                    || sentence.contains(" has reserved a mutable borrow of ")
                    || active_mut
                {
                    if requires_result {
                        let via = &details.pieces[2 + usize::from(other.is_some())];
                        let (call, owner) = &results[via];
                        assert_eq!(owner.as_deref(), Some(label));
                        assert!(sentence.contains(&format!("By {call}’s signature, using ")));
                    }
                    assert!(details.pieces.len() >= 2);
                    active = issues[slot].iter().map(|&p| source.bytes(p)).collect();
                    assert!(!active.is_empty());
                } else if let Some(why) =
                    sentence.strip_prefix(&format!("Using {label} here would keep "))
                {
                    // The conflict links the declaration, the loan and
                    // its first obstacle. Using a whole can also revive
                    // other loans delivered to the same binding.
                    let [owner, issue, lost] = &details.pieces[1 + usize::from(other.is_some())..]
                    else {
                        panic!("missing links for a value carrying borrows")
                    };
                    let (id, (_, x, ..)) = headers
                        .iter()
                        .find(|(_, (_, _, t, ..))| owner == &[*t])
                        .unwrap();
                    let [at] = issue[..] else {
                        panic!("missing borrow")
                    };
                    assert!(issues[id].contains(&at));
                    let [cause] = lost[..] else {
                        panic!("missing conflict")
                    };
                    let (what, obstacle) = why.split_once(" borrowed across the ").unwrap();
                    assert!(what == *x || what == format!("what {x} points to"));
                    let (event, date) = obstacle.split_once(" on L").unwrap();
                    assert!(date.starts_with(&format!("{}.", cause[0])));
                    let mutable = exclusive_issues.contains(&at);
                    let code = match event {
                        "move" => "E0505",
                        "assignment" => "E0506",
                        "end of its scope" => "E0597",
                        "read" if mutable => "E0503",
                        "immutable borrow" if mutable => "E0502",
                        "mutable borrow"
                        | "reservation of a mutable borrow"
                        | "start of the mutable borrow" => {
                            if mutable {
                                "E0499"
                            } else {
                                "E0502"
                            }
                        }
                        "update" => {
                            if mutable {
                                "E0503"
                            } else {
                                "E0506"
                            }
                        }
                        _ => panic!("unexpected conflict {event}"),
                    };
                    let issued = source.bytes(at);
                    if !path.contains(&issued) {
                        path.push(issued.clone());
                    }
                    invalid.push(Conflict {
                        codes: BTreeSet::from([code]),
                        issued,
                        lost: vec![source.bytes(cause)],
                    });
                } else if moved_holder && details.pieces.len() == 1 {
                    assert!(sentence.contains(&format!(", so you can’t use {label}")));
                    assert_eq!(
                        mark.attribute("data-rv-state"),
                        Some("full_privilege_uninit")
                    );
                } else if reference
                    && sentence.contains(", so you can’t use ")
                    && details.pieces.len() >= 4
                {
                    let branching = mark.has_attribute("data-rv-ways");
                    if !branching {
                        let prefix = 1 + usize::from(other.is_some());
                        let evidence = &details.pieces[prefix..];
                        let i = details.pieces.len() - 2;
                        let issue = &details.pieces[i];
                        let issued = source.bytes(issue[0]);
                        let lost = &details.pieces[i + 1..];
                        assert!(!lost.is_empty());
                        // At a result, check the call and all its required loans.
                        // A plain reference instead follows the received pointers
                        // above, including the loan through each intermediate name.
                        let from_result = results.contains_key(&evidence[0]);
                        // A hidden name would assign a different binding.
                        // Only a loss explained by a call goes on to say
                        // which loans using the old value would require.
                        let replaceable = !fixed && other.is_none();
                        if from_result {
                            let [via, others @ .., _, _, _] = evidence else {
                                unreachable!()
                            };
                            let (call, kept) = &results[via];
                            let owners = kept.as_deref().expect("a result loss needs an owner");
                            let what = if replaceable { "that value" } else { name };
                            assert!(sentence.ends_with(&format!(
                                "{} {what} would keep {owners} borrowed.",
                                using(call, via[0])
                            )));
                            for evidence in others.iter().chain([issue]) {
                                let [at] = evidence[..] else {
                                    panic!("expected an issue token")
                                };
                                assert!(issues.values().any(|arrows| arrows.contains(&at)));
                                let site = source.bytes(at);
                                if let Some(expected) = mutable_results.get(via) {
                                    assert!(others.is_empty());
                                    assert_eq!(expected, &at);
                                    assert_eq!(path.last(), Some(&site));
                                } else {
                                    assert!(!path.contains(&site));
                                    path.push(site);
                                }
                            }
                        } else {
                            assert!(!sentence.contains(" would keep "));
                            assert_eq!(evidence.len(), 3, "{name} {sentence}");
                        }
                        assert!(path.contains(&issued), "{name} {sentence}");
                        let was_mutable = exclusive_issues.contains(&issue[0]);
                        let cause = Conflict::read(
                            sentence,
                            issued,
                            lost.iter().map(|p| source.bytes(p[0])).collect(),
                            was_mutable,
                            false,
                        );
                        let suffix = if !replaceable {
                            ""
                        } else if from_result {
                            "’s old value"
                        } else {
                            " until you assign it a new value"
                        };
                        let (_, denial) = sentence.split_once(", so you can’t use ").unwrap();
                        let (object, _) = denial.split_once([',', '.']).unwrap();
                        assert_eq!(object, format!("{name}{suffix}"));
                        if let Some((prefix, tail)) =
                            sentence.split_once(" mutably once its arguments were ready, on L")
                        {
                            assert!(!was_mutable);
                            let (method, _) = prefix.split_once(" borrowed ").unwrap();
                            let (line, _) = tail.split_once(',').unwrap();
                            let line: usize = line.parse().unwrap();
                            let [token] = lost[0][..] else {
                                panic!("activation without a method")
                            };
                            assert!(token[0] < line && line <= a);
                            assert_eq!(
                                method.strip_suffix("()").unwrap_or(method),
                                source.token(token)
                            );
                            assert!(cause.codes.contains("E0502"));
                        }
                        if cause.codes.contains("E0506") {
                            // The replacement is drawn at delivery. Rust points
                            // at the left identifier, even on another row.
                            let [left] = lost[0][..] else {
                                panic!("replacement without one target")
                            };
                            assert!(sentence.contains(&format!(" was reassigned on L{},", left[0])));
                        }
                        invalid.push(cause);
                    } else {
                        // A reborrow can meet a different obstruction on each
                        // base. Read a declaration and an actual issuing token
                        // together. Each such pair opens its own group of links.
                        // The comma before an alternative verb or
                        // a final date need not introduce a new base.
                        let (reasons, _) = sentence.split_once(", so you can’t use ").unwrap();
                        let mut reasons = reasons.rsplit(". ").next().unwrap();
                        // Read the link numbers in this sentence.
                        // A borrow can be mentioned twice, once for
                        // e and once for what e points to.
                        let ordered: Vec<_> = details.items[0]
                            .pieces
                            .iter()
                            .map(|&n| details.pieces[n - 1].clone())
                            .collect();
                        let mut links = &ordered[1 + usize::from(other.is_some())..];
                        if moved_holder {
                            let site = links.last().unwrap()[0];
                            assert_eq!(source.token(site), source.token(token));
                            assert!(sentence.contains(&format!("moved on L{}", site[0])));
                            links = &links[..links.len() - 1];
                        }
                        let pair = |part: &[Vec<[usize; 3]>]| {
                            let [head, issue, ..] = part else {
                                return false;
                            };
                            headers.iter().any(|(s, (_, _, name, ..))| {
                                head.as_slice() == [*name]
                                    && issues.get(s).is_some_and(|sites| sites.contains(&issue[0]))
                            })
                        };
                        // The result site and the other required issues
                        // precede the declaration and issue of each base
                        // that has a conflict on a reaching alternative.
                        let at_result = results.get(&links[0]);
                        let mutable_input = mutable_results.get(&links[0]);
                        if let Some((call, kept)) = at_result {
                            let owners = kept.as_ref().expect("missing required owners");
                            let old = !fixed && other.is_none();
                            let value = if old { "that value" } else { label };
                            let suffix = if old { "’s old value" } else { "" };
                            let prefix = using(call, links[0][0]);
                            let expected = format!(", so you can’t use {label}{suffix}.{prefix} {value} would keep {owners} borrowed.");
                            assert!(sentence.contains(&expected), "{sentence} {expected}");
                            links = &links[1..];
                            while !links.is_empty() && !pair(links) {
                                let [issue] = links[0][..] else {
                                    panic!("missing result loan")
                                };
                                assert!(issues.values().any(|list| list.contains(&issue)));
                                let point = source.bytes(issue);
                                assert!(!path.contains(&point));
                                path.push(point);
                                links = &links[1..];
                            }
                        } else {
                            assert!(!sentence.contains(" would keep "));
                        }
                        let mut used_result = false;
                        while !links.is_empty() {
                            assert!(pair(links), "{sentence} {links:?}");
                            let issue = links[1][0];
                            let issued = source.bytes(issue);
                            let was_mutable = exclusive_issues.contains(&issue);
                            let (_, owner, ..) = headers
                                .values()
                                .find(|(_, _, t, ..)| *t == links[0][0])
                                .unwrap();
                            let direct = reasons.starts_with(&format!("{owner} "));
                            let what = if invalid.is_empty() { "What" } else { "what" };
                            assert!(
                                direct
                                    || reasons.starts_with(&format!("{what} {owner} points to ")),
                                "{owner}: {reasons}"
                            );
                            let end = reasons
                                .match_indices(", or ")
                                .find_map(|(i, t)| {
                                    let tail = &reasons[i + t.len()..];
                                    let (who, _) = tail.split_once(" may have ")?;
                                    headers
                                        .values()
                                        .any(|(_, label, ..)| {
                                            who == *label
                                                || who == format!("what {label} points to")
                                        })
                                        .then_some(i)
                                })
                                .unwrap_or(reasons.len());
                            let phrase = &reasons[..end];
                            reasons = reasons[end..].strip_prefix(", or ").unwrap_or("");
                            if at_result.is_some()
                                && mutable_input.is_none_or(|input| input == &issue)
                            {
                                used_result = true;
                                if let Some(expected) = mutable_input {
                                    assert!(was_mutable);
                                    assert_eq!(&issue, expected);
                                    assert_eq!(path.last(), Some(&issued));
                                } else {
                                    assert!(!was_mutable && !path.contains(&issued));
                                    path.push(issued.clone());
                                }
                                assert!(direct, "{phrase}");
                            } else {
                                assert!(path.contains(&issued), "{name} {sentence}");
                                if !was_mutable && direct {
                                    assert_eq!(path, [issued.clone()]);
                                }
                            }
                            links = &links[2..];
                            let n = (0..links.len())
                                .find(|&i| pair(&links[i..]))
                                .unwrap_or(links.len());
                            let lost = links[..n].iter().map(|p| source.bytes(p[0])).collect();
                            invalid.push(Conflict::read(
                                phrase,
                                issued,
                                lost,
                                was_mutable,
                                branching,
                            ));
                            links = &links[n..];
                        }
                        assert_eq!(used_result, at_result.is_some());
                        assert!(reasons.is_empty() && !invalid.is_empty());
                    }
                } else if reference && sentence.contains(" reborrow of the reference returned by ")
                {
                    let [_, origin] = details.pieces.as_slice() else {
                        panic!("reborrow without call")
                    };
                    assert!(path.len() >= 2);
                    assert_eq!(path.last(), Some(&source.bytes(mutable_results[origin])));
                    let call = results[origin].0;
                    let expected = if pointer {
                        format!("{name} holds a mutable reborrow of the reference returned by {call}. You can read or write through {name}.")
                    } else {
                        format!("{name} holds an immutable reborrow of the reference returned by {call}.")
                    };
                    assert_eq!(sentence, &expected);
                } else if reference
                    && (sentence.contains(" holds the immutable reference returned by ")
                        || sentence.contains(" holds the mutable reference returned by ")
                        || sentence.contains(" holds a slice of the String that "))
                {
                    let [_, origin] = details.pieces.as_slice() else {
                        panic!("reference without call")
                    };
                    let call = results[origin].0;
                    let expected = if let Some(&issue) = mutable_results.get(origin) {
                        assert_eq!(path, [source.bytes(issue)]);
                        assert!(pointer);
                        format!("{name} holds the mutable reference returned by {call}. You can read or write through {name}.")
                    } else if slices.contains(slot) && via_string.contains(origin) {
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
                    // A parameter links to itself, a local has an origin.
                    assert!(matches!(details.pieces.len(), 1 | 2));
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
                    if details.pieces.len() >= 4 {
                        assert_eq!(mask(mark, "data-rv-ways"), 3);
                        let n = details.pieces.len() - 2;
                        assert_eq!(n, if sentence.contains(" or ") { 3 } else { 2 });
                        for i in 0..2 {
                            let [site] = details.pieces[n + i][..] else {
                                panic!("missing issue")
                            };
                            let [owner] = details.pieces[1 + i % (n - 1)][..] else {
                                panic!("missing owner")
                            };
                            assert_eq!(
                                source.token(site).trim_start_matches("r#"),
                                source.token(owner).trim_start_matches("r#")
                            );
                            assert!(issues.values().any(|a| a.contains(&site)));
                        }
                    } else {
                        assert!(matches!(details.pieces.len(), 1 | 2));
                    }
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
                    assert_eq!(read, !active_mut && spent.is_none());
                    assert!(!exclusive);
                }
                if !invalid.is_empty() {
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
                    spent,
                    invalid,
                    path,
                    moved_holder,
                    may_be_empty,
                };
                // Check every break offered by the line.
                for row in a..b {
                    r.gaps.push(Gap {
                        function: f.name.clone(),
                        name: name.to_owned(),
                        row,
                        full: read,
                        exclusive,
                        borrowed_mutably: active_mut,
                        borrowed_immutably: !question.active.is_empty()
                            && (sentence.contains(" is borrowed immutably by ")
                                || kept("immutably")),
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
                        // Before initialization a typed dereference
                        // may lack an expected type (let q; ...).
                        if copies.contains(slot)
                            && (read
                                || moved_holder
                                || !question.active.is_empty()
                                || !question.invalid.is_empty())
                        {
                            question.check(source, row, &load);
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
            Decision::Author { hidden, .. } => {
                assert!(!hidden);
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
                    | Notice::ChosenUse
                    | Notice::ChosenLocal
                    | Notice::ExistingReference
                    | Notice::ChosenResult
                    | Notice::UnitArgument
                    | Notice::Unreachable
                    | Notice::NotPosition
                    | Notice::TestChoice
                    | Notice::CalculationChoice
                    | Notice::AssignmentValue),
                ) => {
                    assert!(f.notice_site.is_some());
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
                Some(Notice::SecondReference) => {
                    let tail = &normalized[f.heading.end..];
                    assert!(tail.contains('=') || tail.contains("if") || tail.contains("match"));
                    Some(Notice::SecondReference)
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
                Some(Notice::MutableReceiver | Notice::Receiver) => {
                    assert!(normalized[..f.heading.start].contains("impl"));
                    assert!(normalized[f.heading.start..f.heading.end].contains("self"));
                    if f.notice == Some(Notice::MutableReceiver) {
                        Some(Notice::MutableReceiver)
                    } else {
                        Some(Notice::Receiver)
                    }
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
                Some(Notice::Substitution) => {
                    assert!(normalized.chars().any(|c|matches!(c,'\0'..='\u{8}'|'\u{b}'|'\u{c}'|'\u{e}'..='\u{1f}'|'\u{fffe}'|'\u{ffff}')));
                    Some(Notice::Substitution)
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
                .push(format!("`{}`", source.title(f, rv.inventory())));
        }
    }
    assert!(groups.next().is_none(), "extra timeline");
    assert_eq!(ids.len(), source.visible.len() + r.marks);
    assert_eq!(reasons.len(), rv.notes().len());
    for ((kind, names), note) in reasons.into_iter().zip(rv.notes()) {
        let reason = match kind {
            Notice::Outside => "RustViz doesn't cover everything used here yet",
            Notice::EarlyReturn => "this version shows `return` only at the end of the function",
            Notice::Loop => "this version doesn’t show loops",
            Notice::Generic => "this version doesn’t show functions with type or const parameters",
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
            Notice::ChosenUse => "this version needs just one function call after the choice, taking only the chosen reference",
            Notice::ChosenLocal => "this version shows a choice of reference only when borrowing parameters",
            Notice::ExistingReference => "an arm passes on an existing reference",
Notice::ChosenResult => "an arm of the choice supplies a reference returned by a call",
            Notice::UnitArgument => "an `if` or `match` supplies `()` as an argument",
            Notice::Unreachable => "this version doesn’t show `unreachable!`",
            Notice::NotPosition => "this version shows `!` only when it reverses the whole `if` test",
            Notice::TestChoice => "an `if` or `match` occurs inside another test",
            Notice::CalculationChoice => "an `if` or `match` is part of a calculation",
            Notice::AssignmentValue => "a `let` uses an assignment containing an `if` or `match` as its value",
            Notice::IfArgument => "an `if` stands inside an argument",
            Notice::MatchArgument => "a `match` stands inside an argument",
            Notice::IfWithReference => {
                "an `if` supplies an argument to a call that takes a reference"
            }
            Notice::MatchWithReference => {
                "a `match` supplies an argument to a call that takes a reference"
            }
            Notice::SecondReference => "a variable initialized with a reference gets another assignment",
            Notice::PatternBinding => "this version doesn’t show patterns that bind a name",
            Notice::PatternFields => {
                "this version doesn’t show patterns with fields, such as `Some(_)`"
            }
            Notice::BlockAssignment => "an assignment has a block on the right",
            Notice::Impl if names.len() == 1 => "it belongs to a trait implementation",
            Notice::Impl => "each belongs to a trait implementation",
            Notice::MutableReceiver if names.len() == 1 => "it takes `self` by mutable reference",
            Notice::MutableReceiver => "each takes `self` by mutable reference",
            Notice::Receiver => "this version needs a shared receiver like `&self`",
            Notice::ResultPlace => {
                "this version can’t tell which value a returned reference points to"
            }
            Notice::MutableSupplier => {
                "a call returns a reference tied to a borrow through a mutable reference"
            }
            Notice::MutableBlock => "a block gives a mutable reference",
            Notice::DropCall if names.len() == 1 => "it calls `drop`",
            Notice::DropCall => "each calls `drop`",
            Notice::Repeated | Notice::DropHint => panic!("single-file 2024 example"),
            Notice::Substitution => "some characters in this file can’t be shown exactly",
            Notice::Crowded => "too much happens on one line",
            Notice::TooLong if names.len() == 1 => "it’s too long",
            Notice::TooLong => "they’re too long",
            Notice::PageLimit => "the page would be too large",
            Notice::Unchecked => unreachable!(),
        };
        assert_eq!(
            note,
            &format!("Not drawn, because {reason}: {}.", names.join(", "))
        );
    }
    r
}
