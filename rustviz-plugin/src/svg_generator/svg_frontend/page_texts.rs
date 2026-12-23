//! Puts a text on each element of the finished page, by the mark it draws.
use super::rv_attrs::escape;
use crate::account::Texts;
use crate::facts::marks::{MarkKind, Marks};
use std::collections::HashMap;

const TEXT: &str = "data-tooltip-text=\"";

/// `texts.of[n]` belongs to `marks.list[n]`. A mark nothing is said about gets
/// none: only a header and a call's sign keep their name.
pub(crate) fn put(svg: &str, marks: &Marks, texts: &Texts) -> String {
    let of: HashMap<String, usize> = marks.elements.iter().map(|(id, m)| (escape(id), *m)).collect();
    let mut out = String::with_capacity(svg.len() * 2);
    let mut rest = svg;
    // (Values are escaped: a `>` ends the tag.)
    while let Some(end) = rest.find('<').and_then(|at| rest[at..].find('>').map(|n| at + n + 1)) {
        let (tag, after) = rest.split_at(end);
        rest = after;
        let value = |name: &str| { let from = tag.find(name)? + name.len(); Some((from, from + tag[from..].find('"')?)) };
        let mark = value("data-rv-id=\"").and_then(|(a, b)| of.get(tag[a..b].split('/').next().unwrap_or("")).or_else(|| of.get(&tag[a..b])));
        let (Some(&n), Some((from, to))) = (mark, value(TEXT)) else { out.push_str(tag); continue };
        let said = texts.of.get(n).filter(|t| !t.is_empty());
        if said.is_none() && matches!(marks.list[n].kind, MarkKind::Header | MarkKind::Function | MarkKind::Frame) { out.push_str(tag); continue; }
        out.push_str(&tag[..from]);
        // (Escaped twice: the page reads the value as HTML.)
        out.push_str(&escape(&said.map_or("", String::as_str).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")));
        out.push_str(&tag[to..]);
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::marks::Mark;

    #[test]
    fn a_text_goes_on_its_own_element() {
        let mark = |kind| Mark { kind, body: None, on: None, to: None, rows: None, events: Vec::new(), path: Default::default(), state: None, without: Vec::new() };
        let marks = Marks { list: vec![mark(MarkKind::Dot), mark(MarkKind::Arrow), mark(MarkKind::Header)],
            elements: vec![("v@L1:dot".into(), 0), ("a>b@L2:arrow".into(), 1), ("hdr:v".into(), 2)] };
        let svg = "<g><circle data-tooltip-text=\"\" data-rv-id=\"v@L1:dot\"/><g data-tooltip-text=\"old\" data-rv-id=\"a&gt;b@L2:arrow\"/><text data-tooltip-text=\"v, mutable\" data-rv-id=\"hdr:v\">v</text></g>";
        let out = put(svg, &marks, &Texts { of: vec!["v is a Vec<u8>.".into(), String::new(), String::new()], claims: vec![], unlinked: 0, unnamed: 0, too_many: 0 });
        assert_eq!(out, "<g><circle data-tooltip-text=\"v is a Vec&amp;lt;u8&amp;gt;.\" data-rv-id=\"v@L1:dot\"/><g data-tooltip-text=\"\" data-rv-id=\"a&gt;b@L2:arrow\"/><text data-tooltip-text=\"v, mutable\" data-rv-id=\"hdr:v\">v</text></g>");
    }
}
