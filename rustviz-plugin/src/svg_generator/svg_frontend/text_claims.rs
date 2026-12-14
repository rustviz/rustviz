//! B1. The only text authority is the final SVG. Until then carry
//! space-separated segment descriptors in the identity channel. Strip
//! these private descriptors even in contract mode, retaining ids only.
use super::{
    rv_attrs,
    statement::{seg_field, Seg},
    timeline_panel::single::SingleBody,
};
use crate::facts::{
    claims::{
        self,
        stated::{Audit, Request, LIMIT},
    },
    CrateFacts,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const KEY: &str = " data-rv-claim=\"";
pub(super) fn attach(attrs: &mut String, segs: &[Seg]) {
    if segs.is_empty() || !claims::enabled() {
        return;
    }
    let mut add = vec![];
    for (i, s) in segs.iter().enumerate() {
        let mut ids = vec![];
        for t in s.tokens.iter().filter(|t| t.starts_with('@')) {
            if let Some(id) = t.strip_prefix("@lost:") {
                let data = serde_json::to_string(&(i, [id], "", "")).unwrap();
                add.push(rv_attrs::escape(&seg_field(&data)));
            } else {
                ids.push(t);
            }
        }
        let data = serde_json::to_string(&(i, ids, &s.qualifier, &s.text)).unwrap();
        add.push(rv_attrs::escape(&seg_field(&data)));
    }
    let data = add.join(" ");
    if let Some(pos) = attrs.find(KEY) {
        let start = pos + KEY.len();
        if let Some(end) = attrs[start..].find('"') {
            attrs.insert_str(start + end, &format!(" {data}"))
        }
    } else {
        attrs.push_str(&format!("{KEY}{data}\""))
    }
}
fn decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        if let Some((name, tail)) = after.split_once(';').filter(|(name, _)| name.len() <= 16) {
            let c = match name {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => name
                    .strip_prefix('#')
                    .and_then(|n| {
                        if let Some(hex) = n.strip_prefix(['x', 'X']) {
                            u32::from_str_radix(hex, 16).ok()
                        } else {
                            n.parse().ok()
                        }
                    })
                    .and_then(char::from_u32),
            };
            if let Some(c) = c {
                out.push(c);
                rest = tail;
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}
/// HTML subset emitted by the tooltip serializers. A br has no
/// textContent. Decode references only *after* identifying markup.
fn visible(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some((prefix, after)) = rest.split_once('<') {
        out.push_str(prefix);
        if let Some((tag, tail)) = after.split_once('>') {
            if tag.starts_with("span ") || matches!(tag, "span" | "/span" | "br" | "br/" | "br /") {
                rest = tail;
                continue;
            }
        }
        out.push('<');
        rest = after;
    }
    out.push_str(rest);
    decode(&out)
}
fn raw(s: &str) -> String {
    visible(&decode(s))
}
type Range = [usize; 2];
fn locate(text: &str, needle: &str) -> Option<Range> {
    if needle.is_empty() {
        return None;
    }
    let start = text.find(needle)?;
    (start == text.rfind(needle)?).then_some([start, start + needle.len()])
}
fn clause(text: &str, body: &str) -> Option<Range> {
    let b = body.trim().trim_end_matches('.');
    let mut found = vec![];
    for form in [b.to_owned(), super::statement::upper_first_plain(b), super::statement::lower_first_plain(b)] {
        if form.is_empty() || !text.contains(&form) {
            continue;
        }
        let mut r = locate(text, &form)?;
        if text[r[1]..].starts_with('.') {
            r[1] += 1;
        }
        if !found.contains(&r) {
            found.push(r)
        }
    }
    (found.len() == 1).then(|| found[0])
}
fn read_segs(value: &str) -> Vec<Seg> {
    value
        .split_whitespace()
        .filter_map(|token| {
            let s = token
                .replace("%7C", "|")
                .replace("%3B", ";")
                .replace("%2C", ",")
                .replace("%20", " ")
                .replace("%25", "%");
            let (_, tokens, qualifier, text): (usize, Vec<String>, String, String) = serde_json::from_str(&s).ok()?;
            Some(Seg { tokens, qualifier, text })
        })
        .collect()
}

#[derive(Default)]
struct Inventory {
    records: Vec<Value>,
    carriers: BTreeMap<String, usize>,
    unbound: BTreeMap<String, usize>,
    errors: Vec<String>,
}

impl Inventory {
    fn scan(&mut self, svg: &str, panel: &str, bodies: &[SingleBody], f: &CrateFacts, audit: &mut Audit) -> String {
        let Ok(doc) = roxmltree::Document::parse(svg) else {
            self.errors.push(format!("cannot parse {panel}"));
            return strip_private(svg);
        };
        let contract = std::env::var_os("RV3_CONTRACT").is_some_and(|s| s == "1");
        let mut output = String::with_capacity(svg.len());
        let mut last = 0;
        let mut ordinal = 0;
        for node in doc.descendants().filter(|n| n.is_element()) {
            let carrier = node.attribute("data-tooltip-text");
            let mut ids = vec![];
            if let Some(html) = carrier {
                let text = visible(html);
                let target = node.attribute("data-rv-id");
                let part = node.attribute("data-rv-part");
                let kind = node.attribute("data-rv-kind").unwrap_or(node.tag_name().name());
                *self.carriers.entry(kind.into()).or_default() += 1;
                let mut segments = read_segs(node.attribute("data-rv-claim").unwrap_or(""));
                if segments.is_empty() {
                    segments.push(Seg::default());
                }
                let mut covered = vec![];
                let mut records = vec![];
                for seg in segments {
                    let guard = seg.tokens.iter().find_map(|s| s.strip_prefix("@guard:"));
                    let qualifier = raw(guard.unwrap_or(&seg.qualifier));
                    let qr = locate(&text, &qualifier);
                    let mut group = vec![];
                    let mut seen = std::collections::BTreeSet::new();
                    for t in &seg.tokens {
                        if !seen.insert(t) {
                            continue;
                        }
                        let Some((b, i)) = t.strip_prefix('@').and_then(|s| s.split_once(':')) else { continue };
                        let (Ok(b), Ok(i)) = (b.parse::<u32>(), i.parse::<u32>()) else { continue };
                        let Some(body) = bodies.iter().find(|x| x.function.body.index.as_u32() == b) else { continue };
                        let Some(reg) = body.claims.as_ref() else { continue };
                        let Some(facts) = f.bodies.iter().find(|x| x.def_id == body.function.body) else { continue };
                        let q = reg.get(i);
                        if matches!(q.template, claims::stated::Template::Moved(_)) && kind != rv_attrs::ARROW {
                            continue;
                        }
                        if !ids.contains(&t[1..].to_string()) {
                            ids.push(t[1..].to_string())
                        }
                        group.push((body, reg, facts, i, q));
                    }
                    let body = raw(&seg.text);
                    let r = if group.iter().any(|x| matches!(x.4.template, claims::stated::Template::Moved(_))) {
                        // The move producer names a complete operand before
                        // its destination. A parent is not a projection and
                        // a field separator is not terminal punctuation.
                        locate(&text, &body).filter(|&[_, end]| {
                            let rest = &text[end..];
                            rest.starts_with(" to ") || rest.starts_with(" into ")
                        })
                    } else if body.is_empty() && group.is_empty() {
                        Some([0, text.len()])
                    } else {
                        clause(&text, &body)
                    };
                    let slice = r.map(|[a, b]| &text[a..b]).unwrap_or(&body);
                    if let Some(r) = r {
                        covered.push(r);
                    }
                    if let Some(r) = qr {
                        covered.push(r);
                    }
                    let mut slots = vec![];
                    let mut bound = vec![];
                    let qualified = !qualifier.is_empty();
                    for &(b, reg, facts, i, ref q) in &group {
                        let requests: Vec<Request> = group.iter()
                            .filter(|x| std::ptr::eq(reg,x.1) && x.4.template == q.template && x.4.local == q.local)
                            .map(|x| x.4.clone()).collect();
                        let ambiguous = r.is_none() || qualified && (qr.is_none() || requests.iter().any(|q| q.qualifier.is_none()));
                        let slot = raw(&q.slot);
                        let sr = r.and_then(|[start, _]| locate(slice, &slot).map(|[a, b]| [a + start, b + start]));
                        slots.push(json!({"text":slot,"range":sr}));
                        bound.push(audit.claim(
                            reg,
                            facts,
                            &b.model,
                            i,
                            &q,
                            &requests,
                            qualified,
                            guard.is_some(),
                            ambiguous,
                        ));
                    }
                    if bound.is_empty() {
                        *self.unbound.entry(kind.into()).or_default() += 1;
                    }
                    records.push(json!({"text":slice,"range":r,"rewrite":guard.map(|_|"guard_edge"),"template":guard.map(|_|"guard_edge"),"slots":slots,"qualifier":qualifier,"qualifier_range":qr,"claims":bound}));
                }
                // Count surviving plain fragments beside an audited clause.
                // Do not try to recover sentence boundaries from English.
                covered.sort();
                let mut end = 0;
                for [a, b] in covered.into_iter().chain([[text.len(); 2]]) {
                    if a > end && text[end..a].chars().any(char::is_alphanumeric) {
                        *self.unbound.entry(kind.into()).or_default() += 1;
                        records.push(json!({"text":&text[end..a],"range":[end,a],"claims":[],"fragment":true}));
                    }
                    end = end.max(b);
                }
                for (index, mut record) in records.into_iter().enumerate() {
                    record["panel"] = json!(panel);
                    record["target"] = json!(target);
                    record["part"] = json!(part);
                    record["kind"] = json!(kind);
                    record["ordinal"] = json!(ordinal);
                    record["clause"] = json!(index);
                    self.records.push(record);
                }
                ordinal += 1;
            }
            if let Some(attr) = node.attribute_node("data-rv-claim") {
                let range = attr.range();
                output.push_str(&svg[last..range.start - 1]);
                if contract && !ids.is_empty() {
                    output.push_str(&format!("{KEY}{}\"", ids.join(" ")))
                }
                last = range.end;
            }
        }
        output.push_str(&svg[last..]);
        output
    }
}
pub(super) fn strip_private(svg: &str) -> String {
    let mut rest = svg;
    let mut out = String::new();
    while let Some((a, b)) = rest.split_once(KEY) {
        out.push_str(a);
        rest = b.split_once('"').map_or("", |p| p.1);
    }
    out.push_str(rest);
    out
}
pub(crate) fn finish(code: &mut String, timeline: &mut String, bodies: &[SingleBody], facts: &CrateFacts) -> Value {
    let mut inv = Inventory::default();
    let mut audit = Audit::new(facts);
    *code = inv.scan(code, "code", bodies, facts, &mut audit);
    *timeline = inv.scan(timeline, "timeline", bodies, facts, &mut audit);
    json!({"version":1,"records":inv.records,"carriers":inv.carriers,"unbound":inv.unbound,
        "errors":inv.errors,"budget":{"limit":LIMIT,"charged":LIMIT-audit.meter.remaining(),"exhausted":audit.exhausted}})
}

#[cfg(test)]
mod tests {
    use super::super::{
        statement::{stmt_attr, Clause, PathQualifier, Statement},
        tooltip_merge::consolidate_tagged,
    };
    use super::*;

    #[test]
    fn text_content_coordinates() {
        let xml = r#"<g data-tooltip-text="λ&lt;br&gt;&lt;span&gt;β&amp;amp;x&lt;/span&gt; &amp;#x1f980; λ"/>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let s = visible(doc.root_element().attribute("data-tooltip-text").unwrap());
        assert_eq!(s, "λβ&x 🦀 λ");
        assert_eq!(locate(&s, "β&x"), Some([2, 6]));
        assert_eq!(locate(&s, "🦀"), Some([7, 11]));
        assert_eq!(locate(&s, "λ"), None);
        assert_eq!(locate("aaa", "aa"), None);
        assert_eq!(locate(&s, "missing"), None);
    }

    fn tagged(id: &str) -> Statement {
        let mut s = Statement::plain("It ends.");
        s.clauses[0].tokens.0.push(id.to_owned());
        s
    }
    #[test]
    fn widening_is_per_clause() {
        let q = PathQualifier::arm("If", "If");
        let a = tagged("@4:1").with_qualifier(q);
        let b = tagged("@4:2");
        let (_, segs) = consolidate_tagged(vec![a, b]);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].tokens, ["@4:1", "@4:2"]);
        assert!(segs[0].qualifier.is_empty());
        assert!(stmt_attr(&segs).is_empty());
        let mut a = tagged("@4:1");
        a.clauses.push(Clause::new("More."));
        a.tokens.0.push("legacy".into());
        let (_, segs) = consolidate_tagged(vec![a, tagged("@4:2")]);
        assert!(segs[0].tokens.contains(&"@4:2".into()));
        assert_eq!(segs[1].tokens, ["legacy"]);
    }
    #[test]
    fn guard_suffix() {
        let a = tagged("@1:2").with_qualifier(PathQualifier::arm("A", "A"));
        let b = tagged("@1:3").with_qualifier(PathQualifier::guard_false_of_arm("ok".into(), Some("A".into())));
        let (lines, segments) = consolidate_tagged(vec![a, b]);
        assert_eq!(lines, ["It ends on either path out of the guard ok."]);
        assert_eq!(locate(&lines[0], "on either path out of the guard ok"), Some([8, 42]));
        assert!(segments[0].tokens.contains(&"@1:3".into()));
    }
}
