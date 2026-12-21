//! Compare the occurrence stream to *both* XML panels, including unbound
//! records. The XML parser has already removed the first escaping layer.
use super::*;
#[derive(Deserialize)]
pub(super) struct Slot {
    pub text: String,
    range: Option<[usize; 2]>,
}
#[derive(Deserialize)]
pub(super) struct Record {
    #[serde(skip)]
    pub row: u32,
    /// Computed from the actual SVG. Never deserialize this from a
    /// producer assertion. A valid claim can cover only a fragment.
    #[serde(skip)]
    pub complete: bool,
    #[serde(skip)]
    pub destination: Option<String>,
    #[serde(skip)]
    pub drawn_fork: Option<(u32, u32)>,
    panel: String,
    pub(super) target: Option<String>,
    part: Option<String>,
    pub kind: String,
    pub ordinal: usize,
    pub clause: usize,
    pub text: String,
    pub range: Option<[usize; 2]>,
    #[serde(default)]
    pub qualifier: String,
    pub qualifier_range: Option<[usize; 2]>,
    pub slots: Option<Vec<Slot>>,
    pub claims: Vec<Claim>,
}
// A range inside a sentence cannot be credited on the strength of
// just one relation. Keep explicit SVG line breaks, bullets and full
// stops. Reject ambiguous neighbours, including a semicolon and a
// destination outside a "Move from x" range. Bound qualifiers have
// already been checked against the visible slice.
pub(super) fn complete(
    text: &str,
    breaks: &[usize],
    [a, b]: [usize; 2],
    qualifier: Option<[usize; 2]>,
) -> bool {
    let start = match qualifier {
        Some([i, j])
            if j <= a
                && text[j..a]
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, ':' | ',')) =>
        {
            i
        }
        Some([i, j]) if i >= a && j <= b => a,
        // A path qualifier can govern a list of complete bullet
        // sentences. Each relation still has to prove that qualifier.
        Some([_, j]) if j <= a && text[j..a].contains('•') => a,
        Some(_) => return false,
        None => a,
    };
    let left = text[..start].trim_end();
    let right = text[b..].trim_start();
    let boundary = |i, j| breaks.iter().any(|&p| i <= p && p <= j);
    let begins = left.is_empty() || left.ends_with(['.', '•']) || boundary(left.len(), start);
    let ends = right.is_empty()
        || right.starts_with('•')
        || text[a..b].trim_end().ends_with('.')
        || right.strip_prefix('.').is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(char::is_whitespace) || rest.starts_with('•')
        })
        || boundary(b, text.len() - right.len());
    begins && ends
}

fn visible(html: &str, breaks: &mut Vec<usize>) -> String {
    let mut s = html;
    let mut out = String::new();
    while !s.is_empty() {
        if let Some((tag, tail)) = s.strip_prefix('<').and_then(|v| v.split_once('>')) {
            if matches!(tag, "span" | "/span" | "br" | "br/" | "br /") || tag.starts_with("span ") {
                if tag.starts_with("br") {
                    breaks.push(out.len());
                }
                s = tail;
                continue;
            }
        }
        if let Some((entity, tail)) = s.strip_prefix('&').and_then(|v| v.split_once(';')) {
            let c = match entity {
                "lt" => Some('<'),
                "gt" => Some('>'),
                "amp" => Some('&'),
                "apos" => Some('\''),
                "quot" => Some('"'),
                "nbsp" => Some('\u{a0}'),
                _ => entity
                    .strip_prefix('#')
                    .and_then(|n| {
                        if let Some(h) = n.strip_prefix(['x', 'X']) {
                            u32::from_str_radix(h, 16).ok()
                        } else {
                            n.parse().ok()
                        }
                    })
                    .and_then(char::from_u32),
            };
            if let Some(c) = c {
                out.push(c);
                s = tail;
                continue;
            }
        }
        let c = s.chars().next().unwrap();
        out.push(c);
        s = &s[c.len_utf8()..];
    }
    out
}

pub(super) fn visit(
    side: &Value,
    panels: [&str; 2],
    mut check: impl FnMut(Record) -> Result<(), String>,
) -> Result<(), String> {
    require(
        side["version"] == 1 && side["errors"].as_array().is_some_and(Vec::is_empty),
        "sidecar version/errors",
    )?;
    let mut records = side["records"].as_array().ok_or("missing records")?.iter().peekable();
    let mut counts = BTreeMap::new();
    let mut legacy = BTreeMap::new();
    for (panel, svg) in ["code", "timeline"].into_iter().zip(panels) {
        let doc = roxmltree::Document::parse(svg).map_err(|e| e.to_string())?;
        let forks = Forks::new(&doc);
        let mut ordinal = 0;
        for n in doc.descendants().filter(|n| n.is_element()) {
            let tagged = n.attribute("data-rv-claim").unwrap_or("");
            let Some(tip) = n.attribute("data-tooltip-text") else {
                require(tagged.is_empty(), "orphan claim tag")?;
                continue;
            };
            let mut breaks = Vec::new();
            let text = visible(tip, &mut breaks);
            let kind = n.attribute("data-rv-kind").unwrap_or(n.tag_name().name());
            *counts.entry(kind.to_owned()).or_insert(0usize) += 1;
            let mut ids = vec![];
            let mut clause = 0;
            let mut covered = vec![false; text.len()];
            while records
                .peek()
                .is_some_and(|r| r["ordinal"] == ordinal && r["panel"] == panel)
            {
                let r = records.next().unwrap();
                if r["fragment"] != true {
                    require(
                        ["qualifier", "qualifier_range", "slots"]
                            .iter()
                            .all(|k| r.get(*k).is_some()),
                        "missing clause fields",
                    )?;
                }
                require(
                    r.get("target").is_some() && r.get("part").is_some() && r.get("range").is_some(),
                    "incomplete record",
                )?;
                let mut rec = Record::deserialize(r).map_err(|e| format!("record {ordinal}: {e}"))?;
                rec.observe_fork(&forks, n);
                // Only the regression key uses the displayed row.
                rec.row = n.attribute("data-rv-line").and_then(|s| s.parse().ok()).unwrap_or(0);
                require(
                    rec.clause == clause
                        && rec.target.as_deref() == n.attribute("data-rv-id")
                        && rec.part.as_deref() == n.attribute("data-rv-part")
                        && rec.kind == kind,
                    "moved or duplicate record",
                )?;
                // Rewriting another clause can materialize a null slots field on an unbound fragment.
                let slots = rec.slots.as_deref().unwrap_or_default();
                require(
                    slots.len() == rec.claims.len() && (rec.slots.is_some() || r["fragment"] == true),
                    "slot count",
                )?;
                require(
                    r["fragment"] != true || rec.claims.is_empty() && rec.range.is_some(),
                    "claim on unbound fragment",
                )?;
                if rec.claims.is_empty() {
                    *legacy.entry(kind.to_owned()).or_insert(0usize) += 1;
                }
                let mut slice = |range: Option<[usize; 2]>, words: &str| -> Result<(), String> {
                    if let Some([a, b]) = range {
                        require(text.get(a..b) == Some(words), "visible text/qualifier slice")?;
                        covered[a..b].fill(true);
                    }
                    Ok(())
                };
                slice(rec.range, &rec.text)?;
                slice(rec.qualifier_range, &rec.qualifier)?;
                rec.complete = rec
                    .range
                    .is_some_and(|range| complete(&text, &breaks, range, rec.qualifier_range));
                if !rec.complete
                    && rec.qualifier.is_empty()
                    && rec.claims.iter().any(|c| c.template == "moved")
                {
                    if let Some([0, end]) = rec.range {
                        rec.destination = text[end..].strip_prefix(" to ").map(str::to_owned);
                    }
                }
                let mut here = BTreeSet::new();
                for (slot, c) in slots.iter().zip(&rec.claims) {
                    if let Some([a, b]) = slot.range {
                        require(
                            rec.range.is_some_and(|[i, j]| i <= a && b <= j) && text.get(a..b) == Some(&slot.text),
                            "slot slice",
                        )?;
                    }
                    require(here.insert(&c.id), "duplicate claim id in clause")?;
                    if !ids.contains(&c.id) {
                        ids.push(c.id.clone())
                    }
                    if c.template == "flow.access" {
                        // "it" must be linked to the exact preceding
                        // sentence, even if a clause was folded away.
                        require(rec.range.is_some_and(|[a, b]| b == text.len()
                            && text[..a].strip_suffix(' ') == c.subject.antecedent.as_deref()),
                            "wrong permission antecedent")?;
                    }
                    if c.template == "moved.unusable" {
                        if let Some([start, _]) = rec.range {
                            require(
                                text[..start].ends_with(&format!("{} is moved into the call and ", slot.text)),
                                "wrong call subject",
                            )?;
                        }
                    }
                }
                check(rec).map_err(|e| format!("#{ordinal}/{clause}: {e}"))?;
                clause += 1;
            }
            require(
                clause > 0 && ids.iter().map(String::as_str).eq(tagged.split_whitespace()),
                &format!("missing records or orphan tag {panel} #{ordinal} {tagged}"),
            )?;
            require(
                text.char_indices().all(|(i, c)| !c.is_alphanumeric() || covered[i]),
                "missing visible fragment",
            )?;
            ordinal += 1;
        }
    }
    require(records.next().is_none(), "orphan record")?;
    require(
        side["carriers"] == serde_json::json!(counts) && side["unbound"] == serde_json::json!(legacy),
        "carrier totals",
    )
}

// Drawing obligation of the split caption. A switch alone cannot prove
// anything about a student's picture. Recover the actual outgoing
// strokes, pairing both sides of a hollow stroke by their SVG part id.
type Line = [f64; 4];
type Lane = (u32, u32, u64, String);
#[derive(Default)]
pub(crate) struct Forks(BTreeMap<Lane, [Vec<Line>; 2]>);

fn mark_body(node: roxmltree::Node<'_, '_>) -> Option<u32> {
    node.attribute("data-rv-mark")?
        .split(';').find_map(|s| s.strip_prefix("b="))?.parse().ok()
}

// The renderer emits absolute coordinates here. Reject transformed
// or explicitly hidden elements rather than comparing different frames.
fn visible_mark(node: roxmltree::Node<'_, '_>) -> bool {
    node.ancestors().all(|n| n.attribute("transform").is_none()
        && n.attribute("display") != Some("none")
        && n.attribute("visibility") != Some("hidden")
        && n.attribute("opacity").is_none_or(|x| x.parse::<f64>().is_ok_and(|a| a > 0.)))
}

impl Forks {
    pub(crate) fn new(doc: &roxmltree::Document<'_>) -> Self {
        let mut forks = Self::default();
        let mut sides = BTreeMap::new();
        for node in doc.descendants().filter(|n| n.has_tag_name("line")
            && n.attribute("data-rv-kind") == Some("branch_line")
            && n.attribute("data-rv-jump").is_none()
            && n.attribute("stroke") != Some("none")
            && visible_mark(*n))
        {
            let Some(body) = mark_body(node) else { continue };
            let Some(hash) = node.attribute("data-hash").and_then(|s| s.parse::<u64>().ok()) else { continue };
            let Some((branch, arm)) = node.attribute("data-rv-leg")
                .and_then(|leg| leg.rsplit('/').next()?.split_once('.')) else { continue };
            let Ok(id) = branch.parse::<u32>() else { continue };
            let arm = match arm { "0" => 0, "1" => 1, _ => continue };
            let Some(var) = node.attribute("data-rv-var") else { continue };
            let key = (body, id, hash, var.to_owned());
            let xy = ["x1","y1","x2","y2"].map(|k| node.attribute(k)
                .and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::NAN));
            if !xy.iter().all(|v| v.is_finite()) || xy[3] <= xy[1] { continue }
            let line = match node.attribute("data-rv-part") {
                Some("line") => xy,
                Some(part @ ("side1" | "side2")) => {
                    let Some((base, suffix)) = node.attribute("data-rv-id").and_then(|s| s.rsplit_once('/')) else { continue };
                    if suffix != part { continue }
                    let Some((other, other_part)) = sides.insert((key.clone(), arm, base), (xy, part)) else { continue };
                    if other_part == part { continue }
                    std::array::from_fn(|i| (xy[i]+other[i])*0.5)
                }
                _ => continue,
            };
            forks.0.entry(key).or_default()[arm].push(line);
        }
        forks
    }
}

impl Record {
    pub(super) fn observe_fork(&mut self, forks: &Forks, n: roxmltree::Node<'_, '_>) {
        if self.kind != "dot" || !n.has_tag_name("circle") { return }
        for c in self.claims.iter().filter(|c| c.template == "binding.fork") {
            let Some(id) = c.subject.fork else { continue };
            if mark_body(n) != Some(c.body) { continue }
            let Some(hash) = n.attribute("data-hash").and_then(|s| s.parse().ok()) else { continue };
            let Some(var) = n.attribute("data-rv-var") else { continue };
            // Repeated names have a presentation ID such as p@b8_p0.x.
            // Compare the reader-facing label, but join the actual rays
            // using the *full* registered ID, body, hash and switch.
            let label = n.attribute("data-rv-label").unwrap_or(var);
            if var != label {
                let Some((root, suffix)) = var.split_once(&format!("@b{}_p", c.body)) else { continue };
                let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
                let field = &suffix[digits..];
                if digits == 0 || !field.is_empty() && !field.starts_with('.')
                    || label != format!("{root}{field}") { continue }
            }
            if !visible_mark(n) || !self.slots.as_ref().is_some_and(|v| v.iter().any(|s| s.text == label)) {
                continue;
            }
            let Some([a,b]) = forks.0.get(&(c.body, id, hash, var.to_owned())) else { continue };
            let [Some(x),Some(y)] = ["cx","cy"].map(|k| n.attribute(k).and_then(|s|s.parse::<f64>().ok())) else { continue };
            let begins = |p: &Line| (x-p[0]).abs()<0.001 && (y-p[1]).abs()<0.001;
            // Separate rays from the dot, in either left/right order.
            if a.iter().any(|p| begins(p) && b.iter().any(|q| begins(q)
                && ((p[2]-x)*(q[3]-y)-(q[2]-x)*(p[3]-y)).abs()>0.01)) {
                self.drawn_fork = Some((c.body,id));
            }
        }
    }
}
