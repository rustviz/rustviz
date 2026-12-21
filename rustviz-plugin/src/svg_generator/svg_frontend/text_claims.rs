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
        stated::{Audit, Request, SourceUse, LIMIT},
    },
    CrateFacts,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

mod binding;
pub(crate) use claims::stated::Binding;
mod borrow;
mod gate;
pub(crate) use borrow::Point;

const KEY: &str = " data-rv-claim=\"";
pub(super) fn attach(attrs: &mut String, segs: &[Seg]) {
    if segs.is_empty() {
        return;
    }
    let mut add = vec![];
    for (i, s) in segs.iter().enumerate() {
        let mut ids = vec![];
        for t in s.tokens.iter().filter(|t| t.starts_with('@')) {
            if let Some(id) = t.strip_prefix("@lost:") {
                if id.starts_with("@point:") || id.starts_with("@binding:") {
                    continue;
                }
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
pub(super) fn raw(s: &str) -> String {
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

struct Change {
    old: String,
    new: String,
    force: &'static str,
}

/// Only standalone producer sentences can change. In particular a
/// collapsed caller explanation also promises that a loan continues.
fn replacement(q: &Request, visible: &str, form: &claims::phrase::Form, qualified: bool) -> Option<Change> {
    use super::statement::{escape_xml_attr, lower_first_plain};
    use claims::{phrase::Form::*, stated::Template::*};
    for what in ["reference", "value"] {
        let base = format!("This is the last use of this {what} in {}", q.slot);
        let old = match q.template {
            LastUse => format!("{base} on this path."),
            SomeLastUse => format!("On some paths from here, {}.", lower_first_plain(&base)),
            OneLastUse => format!("{base} on one control-flow path."),
            _ => return None,
        };
        if raw(&old) != visible {
            continue;
        }
        // Keep any hoisted orientation exactly where it was. Never
        // combine it with a different condition on the same sentence.
        let (new, force) = match form {
            Universal => (format!("{base}."), if qualified { "Conditional" } else { "Universal" }),
            Prefix(words) if !qualified => (format!("{}: {base}.", words.join(", and ")), "Conditional"),
            Complement(words) if !qualified => {
                let conditions: Vec<_> = words.iter().map(|s| lower_first_plain(s)).collect();
                let exception = match conditions.as_slice() {
                    [one] => one.clone(),
                    [path, test] if path.starts_with("on ") => {
                        format!("{path} when {}", test.strip_prefix("if ")?)
                    }
                    _ => return None,
                };
                (format!("{base}, except {exception}."), "Conditional")
            }
            _ => return None,
        };
        return Some(Change { old: escape_xml_attr(&old), new: escape_xml_attr(&new), force });
    }
    None
}

/// Commit all edits to a title atomically. Require a unique XML slice
/// and the same visible range. Rebase every neighboring byte offset,
/// including qualifiers and slots, or leave the original intact.
fn rewrite(xml: &str, text: &str, records: &mut Vec<Value>, changes: Vec<(usize, Change)>) -> Option<String> {
    let mut output = xml.to_owned();
    let mut plain = text.to_owned();
    let mut updated = records.clone();
    for (index, change) in changes {
        let [start, end]: Range = serde_json::from_value(updated[index]["range"].clone()).ok()?;
        let [a, b] = locate(&output, &change.old)?;
        let new = raw(&change.new);
        if plain.get(start..end)? != raw(&change.old) {
            return None;
        }
        output.replace_range(a..b, &change.new);
        plain.replace_range(start..end, &new);
        if raw(&output) != plain {
            return None;
        }
        let delta = new.len() as isize - (end - start) as isize;
        let shift = |v: &mut Value| -> Option<()> {
            if v.is_null() {
                return Some(());
            }
            let [a, b]: Range = serde_json::from_value(v.clone()).ok()?;
            if a >= end {
                *v = json!([a.checked_add_signed(delta)?, b.checked_add_signed(delta)?]);
            } else if b > start {
                return None;
            }
            Some(())
        };
        for (i, r) in updated.iter_mut().enumerate() {
            shift(&mut r["qualifier_range"])?;
            if i == index {
                r["range"] = json!([start, start + new.len()]);
                r["text"] = json!(new);
                let c = &mut r["claims"][0];
                c["computed"] = json!({"old":raw(&change.old),"force":change.force});
                c["stated"]["force"] = json!(change.force);
                c["selected"] = c["support"]["yes"].clone();
                c["audit"] = json!("supported");
                for slot in r["slots"].as_array_mut()? {
                    slot["range"] = json!(locate(&new, slot["text"].as_str()?).map(|[a, b]| [start + a, start + b]));
                }
            } else {
                shift(&mut r["range"])?;
                if let Some(slots) = r["slots"].as_array_mut() {
                    for slot in slots {
                        shift(&mut slot["range"])?;
                    }
                }
            }
        }
    }
    *records = updated;
    Some(output)
}

#[derive(Default)]
struct Inventory {
    records: Vec<Value>,
    carriers: BTreeMap<String, usize>,
    unbound: BTreeMap<String, usize>,
    errors: Vec<String>,
}

impl Inventory {
    fn scan(&mut self, svg: &str, panel: &str, bodies: &[SingleBody], f: &CrateFacts, audit: &mut Audit, checker: &crate::text_oracle::Checker) -> String {
        let Ok(doc) = roxmltree::Document::parse(svg) else {
            self.errors.push(format!("cannot parse {panel}"));
            return strip_private(svg);
        };
        let contract = std::env::var_os("RV3_CONTRACT").is_some_and(|s| s == "1");
        let mut edits = Vec::new();
        let compute = claims::computed();
        let mut ordinal = 0;
        let mut next_point = u32::MAX;
        let mut next_binding = u32::MAX / 2;
        let mut next_relation = u32::MAX / 4;
        let forks = crate::text_oracle::Forks::new(&doc);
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
                // Later layout may append an explanation to a title.
                // Check bare binding labels and states as whole ranges only.
                if matches!(kind, "line" | "branch_line" | "header") {
                    segments.retain(|s| !s.tokens.iter().any(|t| t.starts_with("@binding:")) || raw(&s.text) == text);
                }
                // The implicit whole-arrow range exists only when no
                // other producer supplied a segmentation for the mark.
                if segments.len() > 1 || kind != rv_attrs::ARROW {
                    segments.retain(|s| {
                        !s.text.is_empty()
                            || s.tokens.is_empty()
                            || !s.tokens.iter().all(|t| t.starts_with("@point:") || t.starts_with("@binding:"))
                    });
                }
                if segments.is_empty() {
                    segments.push(Seg::default());
                }
                // A typed CallerHoldEnd can subsume a LastUseIn even
                // though carry_claims cannot match their wording. Move
                // an unranged token only onto its unique surviving proof
                // for the very same loan, binding and read locations.
                let request = |t: &str| {
                    let (b, i) = t.strip_prefix('@')?.split_once(':')?;
                    let body = b.parse::<u32>().ok()?;
                    let reg = bodies.iter().find(|x| x.function.body.index.as_u32() == body)?.claims.as_ref()?;
                    Some((body, reg.get(i.parse().ok()?)))
                };
                let mut direct = std::collections::BTreeSet::new();
                let mut callers = vec![];
                for (index, seg) in segments.iter().enumerate() {
                    for (body, q) in seg.tokens.iter().filter_map(|t| request(t)) {
                        match q.source_use {
                            Some(SourceUse::Direct(loan)) => {
                                direct.insert((body, q.local, loan));
                            }
                            Some(SourceUse::Caller(loan)) if !seg.text.is_empty() => {
                                callers.push((index, body, loan, q));
                            }
                            _ => {}
                        }
                    }
                }
                if !callers.is_empty() {
                    let mut carried = vec![];
                    for seg in segments.iter().filter(|s| s.text.is_empty()) {
                        let [id] = seg.tokens.as_slice() else { continue };
                        let Some((body, q)) = request(id) else { continue };
                        let mut targets = callers.iter().filter(|(_, b, loan, c)| {
                            body == *b && q.source_use == Some(SourceUse::Direct(*loan))
                                && q.template == c.template && q.local == c.local && !q.marks.is_empty()
                                && q.marks == c.marks && q.slot == c.slot && q.qualifier == c.qualifier
                        });
                        if let Some((index, ..)) = targets.next() {
                            if targets.next().is_none() {
                                carried.push((*index, id.clone()));
                            }
                        }
                    }
                    for (index, id) in &carried {
                        segments[*index].tokens.push(id.clone());
                    }
                    segments.retain(|s| !s.text.is_empty() || !carried.iter().any(|(_, id)| s.tokens.as_slice() == std::slice::from_ref(id)));
                }
                let mut covered = vec![];
                let mut records = vec![];
                let mut replacements = vec![];
                for seg in segments {
                    let guard = seg.tokens.iter().find_map(|s| s.strip_prefix("@guard:"));
                    let inline = seg.tokens.iter().filter_map(|t| request(t)).find_map(|(_, q)| {
                        if !matches!(q.template,claims::stated::Template::Loan(..)) {return None}
                        if seg.text.starts_with("If the pattern matches: ") {
                            return Some("If the pattern matches".to_owned());
                        }
                        q.qualifier.filter(|prefix| !prefix.is_empty() && seg.text.starts_with(prefix))
                    });
                    let qualifier = raw(guard.or(inline.as_deref()).unwrap_or(&seg.qualifier));

                    let mut group = vec![];
                    let mut seen = std::collections::BTreeSet::new();
                    for t in &seg.tokens {
                        if !seen.insert(t) {
                            continue;
                        }
                        let Some((b, i)) = t.strip_prefix('@').and_then(|s| s.split_once(':')) else {
                            continue;
                        };
                        let (Ok(b), Ok(i)) = (b.parse::<u32>(), i.parse::<u32>()) else {
                            continue;
                        };
                        let Some(body) = bodies.iter().find(|x| x.function.body.index.as_u32() == b) else {
                            continue;
                        };
                        let Some(reg) = body.claims.as_ref() else { continue };
                        let Some(facts) = f.bodies.iter().find(|x| x.def_id == body.function.body) else {
                            continue;
                        };
                        let q = reg.get(i);
                        if let Some(SourceUse::Caller(loan)) = q.source_use {
                            if !direct.contains(&(b, q.local, loan)) {
                                continue;
                            }
                        }
                        if matches!(q.template, claims::stated::Template::Flow(_)) && seg.text.is_empty() && kind != rv_attrs::ARROW {
                            continue;
                        }
                        if matches!(q.template, claims::stated::Template::Moved(_) | claims::stated::Template::Unusable)
                            && kind != rv_attrs::ARROW
                        {
                            continue;
                        }
                        group.push((body, reg, facts, i, q));
                    }
                    let body = raw(&seg.text);
                    let r = if group.iter().any(|x| matches!(x.4.template, claims::stated::Template::Moved(_))) {
                        let slot = raw(&group[0].4.slot);
                        let capture = format!("Closure capture (move) from {slot}");
                        let source = format!("Move from {slot}");
                        let block = format!("{slot} is moved into");
                        let call = format!("{block} the call");
                        // Match complete producer fragments, including
                        // capitalization changes after path prefixing.
                        let found = [&source, &capture, &call, &block].into_iter().find_map(|fragment| {
                            let [a, b] = clause(&text, fragment)?;
                            let rest = &text[b..];
                            let valid = if fragment == &block {
                                rest.starts_with(' ') && !rest.starts_with(" the call and ")
                            } else if fragment == &call {
                                rest.starts_with(" and ")
                            } else {
                                rest.starts_with(" to ") || rest.starts_with(" into ")
                            };
                            // Keep both arguments in a single sentence. The
                            // checker must establish this exact destination.
                            if fragment == &source && a == 0 && rest.starts_with(" to ")
                                && kind == rv_attrs::ARROW && qualifier.is_empty()
                            {
                                return Some([a, text.len()]);
                            }
                            valid.then_some([a, b])
                        });
                        found
                    } else if body.is_empty() && (group.is_empty() || kind == rv_attrs::ARROW &&
                        group.iter().all(|x| matches!(x.4.template, claims::stated::Template::Loan(..) | claims::stated::Template::Flow(_)))) {
                        Some([0, text.len()])
                    } else {
                        clause(&text, &body)
                    };
                    // A repeated path label can still be unambiguous when
                    // immediately adjacent to a unique producer fragment.
                    let qr = locate(&text, &qualifier).or_else(|| {
                        if qualifier.is_empty() || !group.iter().all(|x| matches!(x.4.template, claims::stated::Template::Loan(..))) {
                            return None;
                        }
                        let prefix = &text[..r?[0]];
                        let before = prefix.strip_suffix(": ").or_else(|| prefix.strip_suffix(", "))?;
                        Some([before.strip_suffix(&qualifier)?.len(), before.len()])
                    });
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
                        let requests: Vec<Request> = group
                            .iter()
                            .filter(|x| std::ptr::eq(reg, x.1) && x.4.template == q.template && x.4.local == q.local)
                            .map(|x| x.4.clone())
                            .collect();
                        let ambiguous = r.is_none()
                            || qualified && (qr.is_none() || requests.iter().any(|q| q.qualifier.is_none()));
                        let slot = raw(&q.slot);
                        let sr = r
                            .filter(|_| q.template != claims::stated::Template::Unusable)
                            .and_then(|[start, _]| locate(slice, &slot).map(|[a, b]| [a + start, b + start]));
                        slots.push(json!({"text":slot,"range":sr}));
                        let (claim, form) = audit.claim(
                            reg,
                            facts,
                            &b.model,
                            i,
                            &q,
                            &requests,
                            qualified,
                            guard.is_some(),
                            ambiguous,
                            |g, home| super::timeline_panel::single::guard_words(b, facts, g, home),
                        );
                        if compute && kind == "dot" && panel == "timeline" && group.len() == 1 && !ambiguous
                            && facts.cfgs[claims::View::Runtime as usize].as_ref().is_some_and(|cfg| !cfg.captured(q.local))
                        {
                            if let Some(change) = replacement(q, slice, &form, qualified) {
                                replacements.push((records.len(), change));
                            }
                        }
                        bound.push(claim);
                    }
                    records.push(json!({"text":slice,"range":r,"rewrite":guard.map(|_|"guard_edge"),"template":guard.map(|_|"guard_edge"),"slots":slots,"qualifier":qualifier,"qualifier_range":qr,"claims":bound}));
                    borrow::bind(&seg.tokens, f, records.last_mut().unwrap(), &mut next_point);
                    binding::bind(&seg.tokens, bodies, f, records.last_mut().unwrap(), &mut next_binding);
                }
                // Count surviving plain fragments beside an audited clause.
                // Do not try to recover sentence boundaries from English.
                covered.sort();
                let mut end = 0;
                for [a, b] in covered.into_iter().chain([[text.len(); 2]]) {
                    if a > end && text[end..a].chars().any(char::is_alphanumeric) {
                        records.push(json!({"text":&text[end..a],"range":[end,a],"claims":[],"fragment":true}));
                    }
                    end = end.max(b);
                }
                if kind == "call" {
                    binding::access(&mut records, &text, &mut next_binding);
                }
                let attr = node.attribute_node("data-tooltip-text").unwrap().range_value();
                let computed = (!replacements.is_empty())
                    .then(|| rewrite(&svg[attr.clone()], &text, &mut records, replacements)).flatten();
                for (index, record) in records.iter_mut().enumerate() {
                    record["panel"] = json!(panel);
                    record["target"] = json!(target);
                    record["part"] = json!(part);
                    record["kind"] = json!(kind);
                    record["ordinal"] = json!(ordinal);
                    record["clause"] = json!(index);
                    binding::companions(record, &mut next_relation);
                    checker.check_at(record, Some((&forks, node)));
                }
                let mut changes=Vec::new();
                let changed = gate::apply(computed.as_deref().unwrap_or(&svg[attr.clone()]), &mut records, &mut changes, checker);
                if changed.is_some() {
                    if let Some(stmt)=node.attribute_node("data-rv-stmt") {
                        edits.push((stmt.range_value(),gate::statements(stmt.value(),&changes)));
                    }
                }
                if let Some(new) = changed.or(computed) {
                    edits.push((attr, new));
                }
                for record in records {
                    let claims = record["claims"].as_array().unwrap();
                    if claims.is_empty() {
                        *self.unbound.entry(kind.into()).or_default() += 1;
                    }
                    for claim in claims {
                        let id = claim["id"].as_str().unwrap().to_owned();
                        if !ids.contains(&id) { ids.push(id); }
                    }
                    self.records.push(record);
                }
                ordinal += 1;
            }
            if let Some(attr) = node.attribute_node("data-rv-claim") {
                let range = attr.range();
                let value =
                    if contract && !ids.is_empty() { format!("{KEY}{}\"", ids.join(" ")) } else { String::new() };
                edits.push((range.start - 1..range.end, value));
            }
        }
        edits.sort_by_key(|(range, _)| range.start);
        let mut output = String::with_capacity(svg.len());
        let mut last = 0;
        for (r, value) in edits {
            output.push_str(&svg[last..r.start]);
            output.push_str(&value);
            last = r.end;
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
pub(crate) fn finish(code: &mut String, timeline: &mut String, bodies: &[SingleBody], facts: &CrateFacts, checker: &crate::text_oracle::Checker) -> Value {
    let mut inv = Inventory::default();
    let mut audit = Audit::new(facts);
    *code = inv.scan(code, "code", bodies, facts, &mut audit, checker);
    *timeline = inv.scan(timeline, "timeline", bodies, facts, &mut audit, checker);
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
