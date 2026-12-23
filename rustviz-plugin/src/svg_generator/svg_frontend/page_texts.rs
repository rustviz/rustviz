//! Puts a text on each element of the finished page, by the mark it draws.
use super::rv_attrs::escape;
use crate::account::Texts;
use crate::facts::marks::{MarkKind, Marks};
use std::collections::{BTreeMap, HashMap};

const TEXT: &str = "data-tooltip-text=\"";

/// `texts.of[n]` belongs to `marks.list[n]`. A mark nothing is said about gets
/// none and answers no pointer: only a call's sign and a frame keep their name, and a header shows its
/// own (not the drawing's "x, immutable": `account::names`).
pub(crate) fn put(svg: &str, marks: &Marks, texts: &Texts) -> String {
    let of: HashMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    let mut out = String::with_capacity(svg.len() * 2);
    let mut rest = svg;
    while let Some(end) = rest.find('<').and_then(|at| tag_end(&rest[at..]).map(|n| at + n)) {
        let (tag, after) = rest.split_at(end);
        rest = after;
        let value = |name: &str| { let from = tag.find(name)? + name.len(); Some((from, from + tag[from..].find('"')?)) };
        let mark = value("data-rv-id=\"").and_then(|(a, b)| {
            let id = unescape(&tag[a..b]);
            // (A part of a mark: `ID/line`. A name can have a slash too.)
            of.get(id.as_str()).or_else(|| of.get(id.rsplit_once('/')?.0)).copied()
        });
        let (Some(n), Some((from, to))) = (mark, value(TEXT)) else { out.push_str(tag); continue };
        let said = texts.of.get(n).filter(|t| !t.is_empty());
        if said.is_none() && matches!(marks.list[n].kind, MarkKind::Function | MarkKind::Frame) { out.push_str(tag); continue; }
        // (A header without a text shows its name.)
        let name = marks.list[n].column().filter(|_| marks.list[n].kind == MarkKind::Header).map(|c| &c.label);
        // (Nothing to say: nothing that answers the pointer.)
        let Some(said) = said.or(name) else {
            out.push_str(&format!("{}{}", &tag[..from], &tag[to..]).replace("tooltip-trigger", "").replacen(' ', " pointer-events=\"none\" ", 1));
            continue;
        };
        out.push_str(&tag[..from]);
        // (Escaped twice: the page reads the value as HTML.)
        out.push_str(&escape(&said.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")));
        out.push_str(&tag[to..]);
    }
    out.push_str(rest);
    out
}

/// `tag` without its text (`tag[from..to]`) and without the class that makes
/// the page listen to it.
fn no_trigger(tag: &str, from: usize, to: usize) -> String {
    let tag = format!("{}{}", tag[..from].trim_end(), &tag[to..]);
    tag.replacen(" class=\"tooltip-trigger\"", "", 1).replacen(" tooltip-trigger\"", "\"", 1)
}

/// The dots and call signs that lie on each other, as indices into `marks.list`:
/// (the dot, the sign).
pub(crate) fn on_one_spot(svg: &str, marks: &Marks) -> Vec<(usize, usize)> {
    let of: HashMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    let value = |tag: &str, name: &str| { let from = tag.find(name)? + name.len(); Some(tag[from..from + tag[from..].find('"')?].to_owned()) };
    let mut spots: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    // (A dot with the drop's triangle is a group: its circle has the place.)
    let mut group = None;
    let mut rest = svg;
    while let Some(end) = rest.find('<').and_then(|at| tag_end(&rest[at..]).map(|n| at + n)) {
        let tag = &rest[rest.find('<').unwrap_or(0)..end];
        rest = &rest[end..];
        let mark = value(tag, " data-rv-id=\"").and_then(|id| of.get(unescape(&id).as_str()).copied());
        if tag.starts_with("<g ") { group = mark; continue; }
        if tag.starts_with("</g>") { group = None; continue; }
        let at = if tag.starts_with("<circle ") { [" cx=\"", " cy=\""] } else if tag.starts_with("<use ") { [" x=\"", " y=\""] } else { continue };
        let (Some(n), Some(x), Some(y)) = (mark.or(group), value(tag, at[0]), value(tag, at[1])) else { continue };
        if matches!(marks.list[n].kind, MarkKind::Dot | MarkKind::Call) { spots.entry((x, y)).or_default().push(n); }
    }
    let mut both: Vec<_> = spots.into_values().filter_map(|on| match on[..] {
        [a, b] if a != b => match (marks.list[a].kind, marks.list[b].kind) {
            (MarkKind::Dot, MarkKind::Call) => Some((a, b)),
            (MarkKind::Call, MarkKind::Dot) => Some((b, a)),
            _ => None,
        },
        _ => None,
    }).collect();
    both.sort_unstable();
    both
}

/// Behind the `>` that ends a tag: one in an attribute's value (`a>b@L2:arrow`)
/// doesn't, escaped or not.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn unescape(value: &str) -> String {
    value.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::marks::Mark;

    #[test]
    fn a_sign_lies_on_the_dot_under_it() {
        let mark = |kind| Mark { kind, body: None, on: None, to: None, rows: None, events: Vec::new(), path: Default::default(), state: None, asked: None, because: Vec::new(), falls: None, gone: Vec::new(), without: Vec::new() };
        let marks = Marks { list: vec![mark(MarkKind::Dot), mark(MarkKind::Call), mark(MarkKind::Dot), mark(MarkKind::Call)],
            elements: vec![("v@L1:dot".into(), 0), ("v@L1:call".into(), 1), ("w@L1:dot".into(), 2), ("w@L2:call".into(), 3)] };
        let svg = "<g data-rv-id=\"v@L1:dot\"><circle cx=\"70\" cy=\"5\"/></g><circle cx=\"90\" cy=\"5\" data-rv-id=\"w@L1:dot\"/><use data-hash=\"1\" x=\"70\" y=\"5\" data-rv-id=\"v@L1:call\"/><use x=\"90\" y=\"25\" data-rv-id=\"w@L2:call\"/>";
        assert_eq!(on_one_spot(svg, &marks), [(0, 1)]);
    }

    /// (And a mark without one is no trigger.)
    #[test]
    fn a_text_goes_on_its_own_element() {
        let mark = |kind| Mark { kind, body: None, on: None, to: None, rows: None, events: Vec::new(), path: Default::default(), state: None, without: Vec::new(), asked: None, because: Vec::new(), falls: None, gone: Vec::new() };
        let column = crate::facts::marks::Column { hash: 1, body: None, places: vec![], label: "v".into() };
        let header = Mark { on: Some(crate::facts::marks::End::Column(column)), ..mark(MarkKind::Header) };
        let marks = Marks { list: vec![mark(MarkKind::Dot), mark(MarkKind::Arrow), header],
            elements: vec![("v@L1:dot".into(), 0), ("a>b@L2:arrow".into(), 1), ("hdr:v".into(), 2)] };
        let svg = "<g><circle data-tooltip-text=\"\" data-rv-id=\"v@L1:dot\"/><g data-tooltip-text=\"old\" data-rv-id=\"a&gt;b@L2:arrow\"/><text data-tooltip-text=\"v, mutable\" data-rv-id=\"hdr:v\">v</text></g>";
        let out = put(svg, &marks, &Texts { refused: vec![], of: vec!["v is a Vec<u8>.".into(), String::new(), String::new()], claims: vec![], repaired: vec![], unlinked: 0, unnamed: 0, too_many: 0, vars: Default::default(), plain: vec![Default::default(); 3] });
        // An id as the drawing writes it today, its `>` not escaped.
        let raw = put(&svg.replace("a&gt;b", "a>b"), &marks, &Texts { refused: vec![], of: vec!["v is a Vec<u8>.".into(), "a moves to b.".into(), String::new()], claims: vec![], repaired: vec![], unlinked: 0, unnamed: 0, too_many: 0, vars: Default::default(), plain: vec![Default::default(); 3] });
        assert!(raw.contains("data-tooltip-text=\"a moves to b.\" data-rv-id=\"a>b@L2:arrow\"") && !raw.contains("old"), "{raw}");
        assert_eq!(out, "<g><circle data-tooltip-text=\"v is a Vec&amp;lt;u8&amp;gt;.\" data-rv-id=\"v@L1:dot\"/><g pointer-events=\"none\" data-tooltip-text=\"\" data-rv-id=\"a&gt;b@L2:arrow\"/><text data-tooltip-text=\"v\" data-rv-id=\"hdr:v\">v</text></g>");
    }
}
