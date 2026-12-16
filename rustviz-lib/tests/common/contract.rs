//! The teaching-contract coverage check (cov1), test side.
//!
//! The plugin (`RV3_CONTRACT=1`) lists, for every mark the
//! single-source renderer draws, the facts the teaching contract requires
//! it to state and the claims it forbids, from the drawing model
//! (`rustviz-plugin/src/svg_generator/svg_frontend/contract.rs`, in
//! `facts["contract"]`). This module reads the SVG's tooltips against
//! those lists. What a mark's tooltip states is read through phrase
//! families, one per fact key (`states`, `claims`). A fact on a dot also
//! counts when an arrow at the dot, the call icon there or the stroke that
//! starts there states it (G4).
//!
//! S5 (CR67): the transfer census's roles are judged on the final SVG, not
//! on the plugin's records: each serialized tooltip line carries the
//! effects it states (`data-rv-stmt`, written in contract mode only, after
//! every merge), and a role is named only by a line tagged with its
//! effect (`svg_statements`, `names_role`).
//!
//! `check` gives one `Judged` per mark and per census item; `Tally` sums
//! them per mark kind (Book figures apart) and per fixture and rule for the
//! baseline (`contract_coverage_single.tsv`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One tooltip-bearing element of the timeline.
#[derive(Clone, Debug)]
pub struct SvgMark {
    pub elem: String,
    pub var: String,
    pub to: String,
    pub line: usize,
    pub line_end: Option<usize>,
    pub detail: String,
    pub hash: String,
    pub leg: Option<String>,
    /// A model-labelled stroke arriving at a dot, not leaving it (G4).
    pub incoming: bool,
    /// Which of several marks sharing one `data-rv-id` base this element
    /// belongs to (`#2` in `x@L3-4:line:full_privilege#2/side1`; 1 if none).
    pub ordinal: usize,
    /// The fact effects the mark stands for (`data-rv-effect`, D25).
    pub effects: Vec<String>,
    pub text: String,
}

/// bkfix2 5: a tooltip whose notes are all on one path names it once, as
/// a lead-in line before its bullets ("If the condition is false:<br>• A<br>•
/// B"). The lead-in qualifies every bullet, so the tests read each bullet
/// with it, as the plugin wrote them before (`tooltip_merge::render`):
/// "• If the condition is false: A<br>• If the condition is false: B".
/// `t` is the attribute's decoded value, lines separated by `<br>`.
pub fn expand_lead_in(t: &str) -> String {
    let plain = |s: &str| {
        let mut out = String::new();
        let mut tag = false;
        for c in s.chars() { match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => {} } }
        out.trim().to_owned()
    };
    let parts: Vec<&str> = t.split("<br>").collect();
    let [head, rest @ ..] = parts.as_slice() else { return t.to_owned() };
    let lead = plain(head);
    if rest.len() < 2 || !lead.ends_with(':') || lead.starts_with('\u{2022}') || !rest.iter().all(|p| plain(p).starts_with("\u{2022} ")) {
        return t.to_owned();
    }
    // (txfix7 E: a closure's `return` is worded as a function's, "If the
    // closure returns through …", and expands the same way.)
    const COMMA: [&str; 7] = ["On an outgoing branch", "If the function returns through ", "If the closure returns through ", "On an alternative control-flow path from this row",
        "On an alternative path inside this macro invocation", "On the early-return ", "If this match guard fails"];
    let comma = COMMA.iter().any(|c| lead.starts_with(c));
    let head = head.trim_end().strip_suffix(':').unwrap_or(head);
    rest.iter().map(|p| {
        let body = p.trim_start().strip_prefix("\u{2022} ").unwrap_or(p);
        if comma {
            let mut c = body.chars();
            let body = match (c.next(), c.next()) {
                (Some(f), Some(g)) if f.is_ascii_uppercase() && g.is_ascii_lowercase() => f.to_ascii_lowercase().to_string() + &body[1..],
                _ => body.to_owned(),
            };
            format!("\u{2022} {head}, {body}")
        } else { format!("\u{2022} {head}: {body}") }
    }).collect::<Vec<_>>().join("<br>")
}

/// A tooltip as a student reads it: no markup, `<br>` as ` | `.
pub fn clean(t: &str) -> String {
    let t = expand_lead_in(t);
    let mut out = String::with_capacity(t.len());
    let mut rest = t.replace("<br>", " | ").replace("<br/>", " | ");
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        match rest[i..].find('>') {
            Some(j) => rest = rest[i + j + 1..].to_owned(),
            None => { rest = String::new(); }
        }
    }
    out.push_str(&rest);
    // (`&nbsp;`: a string literal's spaces, which the page keeps; the
    // contract reads text with its whitespace collapsed, as before bkfix3.)
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&nbsp;", " ").replace("&amp;", "&")
        .split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every element with a tooltip (headers and function columns aside).
pub fn svg_marks(svg: &str) -> Vec<SvgMark> {
    let doc = match roxmltree::Document::parse(svg) { Ok(d) => d, Err(_) => return Vec::new() };
    let mut out = Vec::new();
    for n in doc.descendants() {
        let Some(t) = n.attribute("data-tooltip-text") else { continue };
        let elem = n.attribute("data-rv-kind").unwrap_or("-");
        // (A call's logo carries census statements only: each is read where
        // its census item says it went, D46.)
        if matches!(elem, "header" | "fn" | "code_line") { continue; }
        out.push(SvgMark {
            elem: elem.to_owned(),
            var: n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")).unwrap_or("").to_owned(),
            to: n.attribute("data-rv-to-label").or_else(|| n.attribute("data-rv-to")).unwrap_or("").to_owned(),
            line: n.attribute("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0),
            line_end: n.attribute("data-rv-line-end").and_then(|l| l.parse().ok()),
            // (Less the checker-only end tags, T5's `runs_no_further` and
            // `exits_only`: they state nothing, and the plugin's records
            // are taken before the column's last mark is known.)
            detail: n.attribute("data-rv-event").or(n.attribute("data-rv-state")).unwrap_or("").split(' ')
                .filter(|e| !matches!(*e, "runs_no_further" | "exits_only")).collect::<Vec<_>>().join(" "),
            hash: n.attribute("data-hash").unwrap_or("").to_owned(),
            leg: n.attribute("data-rv-leg").map(str::to_owned),
            incoming: n.attribute("data-rv-incoming") == Some("true"),
            ordinal: n.attribute("data-rv-id").and_then(|id| id.split('/').next())
                .and_then(|base| base.rsplit_once('#')).and_then(|(_, n)| n.parse().ok()).unwrap_or(1),
            effects: n.attribute("data-rv-effect").unwrap_or("").split_whitespace().map(str::to_owned).collect(),
            text: clean(t),
        });
    }
    out
}

/// D46: the tooltips of calls' logos and icons, where a statement with no
/// mark of its function on its row goes (D46.4: never a function header).
pub fn svg_homes(svg: &str) -> Vec<String> {
    let Ok(doc) = roxmltree::Document::parse(svg) else { return Vec::new() };
    doc.descendants().filter(|n| matches!(n.attribute("data-rv-kind"), Some("fn" | "call")))
        .filter_map(|n| n.attribute("data-tooltip-text").map(clean)).collect()
}

/// S5: one tagged statement of the final SVG: an element's `data-rv-stmt`
/// segment (the effects a clause states, its path qualifier and its text)
/// whose text is in that element's tooltip as the student reads it. A
/// segment whose text isn't there states nothing.
#[derive(Clone, Debug)]
pub struct StmtLine {
    pub elem: String,
    pub var: String,
    /// The column's own label where it has one (`data-rv-label`).
    pub label: String,
    pub line: usize,
    /// The qualifier and the clause, as the tooltip shows them.
    pub text: String,
    pub tokens: Vec<String>,
}

/// A text as compared for containment: as the student reads it (`clean`
/// once, both sides at the parsed attribute's level: a segment is first
/// `seg_text_decoded`), without code-span backticks, case or repeated
/// periods. (Cleaning twice would read a decoded `a < b` as a tag and cut
/// the rest of the tooltip, S5c.)
/// (S5d: a clause that spans two tooltip lines is written with a period
/// at the line break, `whole. | p still owns p.y`; its segment has none.
/// Neither side's period there is read.)
pub fn stmt_norm(text: &str) -> String {
    let t = clean(text).replace('`', "").to_lowercase().replace(". |", " |");
    let mut out = String::with_capacity(t.len());
    for c in t.chars() { if !(c == '.' && out.ends_with('.')) { out.push(c); } }
    out.trim().trim_end_matches('.').trim().to_owned()
}

/// A segment's text as its element's tooltip attribute reads once the SVG
/// is parsed: a clause is written into the tooltip with its entities as they
/// are (`Box&lt;i32&gt;`, `&lt;span…`), one level more escaped than the
/// parsed attribute.
pub fn seg_text_decoded(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

fn seg_decode(field: &str) -> String {
    field.replace("%20", " ").replace("%2C", ",").replace("%3B", ";").replace("%7C", "|").replace("%25", "%")
}

/// S5: an element's `data-rv-stmt` segments: (tokens, qualifier, text).
pub fn stmt_segments(attr: &str) -> Vec<(Vec<String>, String, String)> {
    attr.split(' ').filter(|s| !s.is_empty()).filter_map(|seg| {
        let mut parts = seg.splitn(3, ';');
        let (tokens, qualifier, text) = (parts.next()?, parts.next()?, parts.next()?);
        Some((tokens.split(',').filter(|t| !t.is_empty()).map(seg_decode).collect(), seg_decode(qualifier), seg_decode(text)))
    }).collect()
}

/// S5: every tagged statement in the SVG whose texts are in its element's
/// tooltip (any element: dots, strokes, calls' logos, headers, notes), and
/// the number of segments whose texts aren't (they state nothing).
pub fn svg_statements_checked(svg: &str) -> (Vec<StmtLine>, usize) {
    let Ok(doc) = roxmltree::Document::parse(svg) else { return (Vec::new(), 0) };
    let mut out = Vec::new();
    let mut absent = 0;
    for n in doc.descendants() {
        let (Some(raw), Some(stmt)) = (n.attribute("data-tooltip-text"), n.attribute("data-rv-stmt")) else { continue };
        // (S5d: a stroke's bevel is the joint of two pieces, not a mark: it
        // carries both pieces' segments and the first one's tooltip. Each
        // piece's own element states its segments.)
        if n.attribute("data-rv-part").is_some_and(|p| p.starts_with("bevel")) { continue; }
        let tip = stmt_norm(raw);
        let elem = n.attribute("data-rv-kind").unwrap_or("-").to_owned();
        // (The column as the census names it, `data-rv-var`: a dot's own
        // column is the subject of its sentences.)
        let var = n.attribute("data-rv-var").unwrap_or("").to_owned();
        let label = n.attribute("data-rv-label").unwrap_or("").to_owned();
        let line = n.attribute("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0);
        for (tokens, qualifier, text) in stmt_segments(stmt) {
            let (text, qualifier) = (seg_text_decoded(&text), seg_text_decoded(&qualifier));
            let shown = |t: &str| { let t = stmt_norm(t); t.is_empty() || tip.contains(&t) };
            if !shown(&text) { absent += 1; continue; }
            // (A qualifier the tooltip words otherwise, a suffix "(on the
            // path where …)" or a hoisted lead-in it shares, isn't read.)
            let qualifier = if shown(&qualifier) { qualifier } else { String::new() };
            // (Read as the tooltip's own text is, `clean` once: generics such
            // as `Vec<_>` and comparisons such as `a < b` stay.)
            let text = if qualifier.is_empty() { clean(&text) } else { format!("{}: {}", clean(&qualifier), clean(&text)) };
            out.push(StmtLine { elem: elem.clone(), var: var.clone(), label: label.clone(), line, text, tokens });
        }
    }
    (out, absent)
}

/// S5e: the final SVG's declaration of what it left out on purpose
/// (`data-rv-unplaced` on the timeline, contract mode only): each tag a
/// declared statement carries, with its modes (`nohome`, `implied`).
pub fn svg_unplaced(svg: &str) -> HashMap<String, BTreeSet<String>> {
    let mut out: HashMap<String, BTreeSet<String>> = HashMap::new();
    let Ok(doc) = roxmltree::Document::parse(svg) else { return out };
    for v in doc.descendants().filter_map(|n| n.attribute("data-rv-unplaced")) {
        for entry in v.split(' ').filter(|e| !e.is_empty()) {
            let f: Vec<&str> = entry.split(';').collect();
            let (Some(mode), Some(tokens)) = (f.first(), f.get(5)) else { continue };
            for t in tokens.split(',').filter(|t| !t.is_empty()) {
                out.entry(seg_decode(t)).or_default().insert((*mode).to_owned());
            }
        }
    }
    out
}

pub fn svg_statements(svg: &str) -> Vec<StmtLine> {
    svg_statements_checked(svg).0
}

/// S5: the `data-rv-stmt` tags a census item's statement may carry: its
/// own (`stmt`), and for a loan's end its holder's end at the same
/// occurrence (`HoldEnd`).
fn stmt_tags(c: &serde_json::Value) -> Vec<String> {
    c["stmt"].as_str().map(|t| {
        let mut v = vec![t.to_owned()];
        if t.contains("#BorrowEnd@") { v.push(t.replacen("#BorrowEnd@", "#HoldEnd@", 1)); }
        v
    }).unwrap_or_default()
}

/// tr2, S5: whether a tagged line names a role's place (or call, or
/// construct) as a whole name: not inside another name, and not a field or
/// a method of another place (`p.r` doesn't name `r`, `k.r.len` doesn't
/// name `len`, `h's` doesn't name `s`). A phrase that starts a sentence is
/// capitalized. (The role
/// census's own reading, moved here from the plugin's `names_place` with
/// the census itself.)
pub fn names_role(text: &str, name: &str) -> bool {
    // (Code spans lose their backticks in the text: compare without them.)
    let text = text.replace('`', "");
    let text = text.as_str();
    let name = name.replace('`', "").split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() { return false; }
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let hit = |n: &str| text.match_indices(n).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + n.len()..].chars().next();
        let inside_before = before.is_some_and(|c| word(c) || c == '.' || c == ':') && n.chars().next().is_some_and(word);
        let inside_after = after.is_some_and(word) && n.chars().next_back().is_some_and(word);
        // (Nor the `s` of a possessive, "h's", or the `t` of "can't": an
        // apostrophe after a letter is inside a word, as `names` reads it.)
        let possessive = before == Some('\'') && text[..i - 1].chars().next_back().is_some_and(word);
        !inside_before && !inside_after && !possessive
    });
    if hit(&name) { return true; }
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if name.contains(' ') && c.is_ascii_lowercase() => hit(&(c.to_ascii_uppercase().to_string() + chars.as_str())),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Phrase families: what a text states (one place for all of them).
// ---------------------------------------------------------------------------

fn any(lc: &str, words: &[&str]) -> bool {
    words.iter().any(|w| lc.contains(w))
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `name` occurs in `text` as a whole name (not inside another).
///
/// lfH: both are read as places, not spellings (`place_written`): a
/// fact's MIR spelling (`(*y)`, `(*v)[0]`, `(*self).n`) and the source
/// spelling a sentence uses (`*y`, `v[0]`, `self.n`) are one place, and a
/// code span's backticks are no part of a name. Renaming how a sentence
/// spells a place never un-credits the fact.
pub fn names(text: &str, name: &str) -> bool {
    names_as_written(&place_written(text), &place_written(name))
}

fn names_as_written(text: &str, name: &str) -> bool {
    // (bkfix2 7: an element place, `v[_]`, written as words: "an element of
    // `v`", as the reference's own note names it.)
    if let Some(base) = name.strip_suffix("[_]").filter(|b| !b.is_empty() && !b.contains(' ')) {
        if names_exact(text, &format!("element of {base}")) { return true; }
    }
    // (fx5: a place written as words ("a shared reference to x") that starts
    // a sentence is capitalized, not in code font.)
    if name.contains(' ') && name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        let mut chars = name.chars();
        let capitalized = chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default();
        if names_exact(text, &capitalized) { return true; }
    }
    names_exact(text, name)
}

/// lfH: a place (or a phrase naming places) as the student writes it, the
/// census's one spelling: no code-span backticks, and MIR's dereference
/// forms as the source spells them (the plugin's `single::source_written`):
/// a field or an element reached through a reference or a `Box` is
/// auto-dereferenced (`(*self).n` is `self.n`, `(*v)[0]` is `v[0]`), and
/// a whole dereference is `*y`, not `(*y)`.
pub fn place_written(label: &str) -> String {
    let mut out = label.replace('`', "");
    let mut from = 0;
    while let Some(start) = out[from..].find("(*").map(|i| from + i) {
        from = start + 2;
        let Some(len) = out[from..].find(')') else { break };
        let base = out[from..from + len].to_owned();
        let place = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '*');
        if base.is_empty() || !base.chars().all(place) || base.starts_with('.') || base.ends_with('.') { continue; }
        let after = &out[from + len + 1..];
        // (A field is `.` and a name; `.` and a space ends a sentence.)
        let projected = after.starts_with('[') || after.strip_prefix('.').is_some_and(|f| f.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        let written = if projected { base } else { format!("*{base}") };
        out.replace_range(start..from + len + 1, &written);
        from = 0;
    }
    out
}

/// The spellings `after_name` looks for: the fact's own and the written
/// place's (`place_written`), since forbidden claims are read in the raw
/// text (their phrase families keep backticks: "the `break` at").
fn spellings(name: &str) -> Vec<String> {
    let mut out = vec![name.to_owned()];
    let written = place_written(name);
    if written != name { out.push(written); }
    out
}

fn names_exact(text: &str, name: &str) -> bool {
    // (One of several holders, the facts' `a|b`, is said "a or b": each named.)
    if name.contains('|') && !name.contains(' ') && !name.contains("||") { return name.split('|').all(|part| names(text, part)); }
    // (`clean` collapses a text's whitespace runs; read a name, the
    // literal `"   "`, the same way.)
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.as_str();
    !name.is_empty() && text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + name.len()..].chars().next();
        // (The `t` of "can't" is no name: an apostrophe between letters is
        // inside a word, `'s` after a name is not.)
        let inside_before = before == Some('\'') && text[..i - 1].chars().next_back().is_some_and(ident);
        let contraction_after = after == Some('\'') && text[i + name.len() + 1..].starts_with('t')
            && !text[i + name.len() + 2..].chars().next().is_some_and(ident);
        !before.is_some_and(ident) && !inside_before && !contraction_after && !after.is_some_and(|c| ident(c) && !name.ends_with('!'))
    })
}

/// "mutable" not as part of "immutable".
fn says_mutable(lc: &str) -> bool {
    lc.match_indices("mutabl").any(|(i, _)| !lc[..i].ends_with("im")) || lc.contains("unique")
}

fn says_shared(lc: &str) -> bool {
    any(lc, &["immutabl", "shared", "read-only", "read only"])
}

fn usable(lc: &str, how: &str) -> bool {
    match how {
        "full" => any(lc, &["owner", "owns", "holds", "usable", "can be used", "can read", "acquires", "value", "resource"]),
        "readonly" => any(lc, &["read-only", "read only", "only read", "can read", "shared", "immutably borrowed", "can't be modified",
            "can't be changed", "can't be written", "can't be mutated", "cannot be modified",
            // (K7, lfH: a two-phase reservation's stroke, now drawn read-only:
            // "until that call starts, v can still be read, but not changed".)
            "can still be read, but not changed", "is reserved for a mutable borrow, so you can't change or move"]),
        "unusable" => any(lc, &["can't be used", "cannot be used", "mutably borrowed", "unusable", "can't be read", "can't use", "cannot use", "not usable",
            "can't be accessed", "no access", "prevents using"]),
        "partial" => any(lc, &["partial", "partly", "part of", "as a whole", "rest of", "some of its", "moved out of"]),
        "moved" => any(lc, &["was moved", "moved out", "already moved", "has been moved"]),
        "unassigned" => any(lc, &["no value yet", "not initialized", "uninitialized", "never initialized", "never assigned", "hasn't been made yet"]),
        "maybe" => any(lc, &["may ", "might", "maybe", "some paths", "possibly", "one path", "if ", "depending", "borrow checker"]),
        _ => false,
    }
}

fn dropped(lc: &str, how: &str) -> bool {
    let drop = any(lc, &["drop", "freed", "deallocat"]);
    match how {
        "drops" => drop,
        "nothing_to_drop" => any(lc, &["nothing is dropped", "nothing to drop", "no resource is dropped", "no value is dropped", "isn't dropped",
            "not dropped", "drops nothing", "nothing left to drop", "was moved", "already moved", "moved out", "no value to drop",
            "no resource to drop", "nothing is freed", "has no value", "holds no", "was never",
            // (An enum whose selected variant has no fields, cn2 N4.)
            "no payload remains to drop"]),
        "drops_rest" => drop && any(lc, &["rest", "remaining", "other field", "still-owned", "initialized part", "field", "parts", "what's left", "allocation",
            "so only", "values that are still there",
            // (S5b: read per clause, a parent's own drop sentence that says
            // a part may have moved out and what is dropped states the rest.)
            "moved out"]),
        "drops_if_init" => drop && any(lc, &["if ", "only", "still", "whether", "flag", "may", "on the path", "path"]),
        _ => drop,
    }
}

/// Whether `text` states the fact `fact` with `args`.
pub fn states(fact: &str, args: &[String], text: &str) -> bool {
    let lc = text.to_lowercase();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    let name = |n: &str| match n {
        "<caller>" => lc.contains("caller") || lc.contains("return") && !any(&lc, &["isn't returned", "not returned"]),
        "<static>" => any(&lc, &["literal", "constant", "static", "\""]),
        // (A `ref` parameter's slot, the argument local the binding
        // borrows: "the argument passed in for this parameter", cn2 N4.)
        "<temporary>" => any(&lc, &["temporar", "the argument passed in for this parameter", "the loop iterator"]),
        "<iterator>" => lc.contains("iterator"),
        "temporary" => names(text, n) || lc.contains("the loop iterator"),
        // (A closure passed to a call, the facts' `closure apply`, is "the
        // closure passed to apply", as the lend that made the borrow says.)
        _ if n.starts_with("closure ") => names(text, n) || n.strip_prefix("closure ").is_some_and(|call|
            text.match_indices("closure passed to ").any(|(i, m)| {
                let rest = &text[i + m.len()..];
                rest.starts_with(call) && !rest[call.len()..].chars().next().is_some_and(ident)
            })),
        _ => names(text, n) || n.contains("::") && names(text, n.rsplit("::").next().unwrap_or(n)),
    };
    match fact {
        // A desugared protocol's transfer (D13), folded into the written
        // source's mark: it names the source and states the protocol's
        // effect in the student's terms, not the compiler's call.
        "protocol_transport" => {
            name(arg(0)) && match arg(2) {
                "for-loop" => any(&lc, &["iterator", "each element", "each pass"]),
                "try" => any(&lc, &["`?`", "successful", "residual"]),
                "closure-call" => any(&lc, &["closure call", "called", "call to"]),
                "index" => any(&lc, &["element", "indexed", "[", "index"]),
                // (D19: a dereference the student wrote is named by its expression, `*guard`.)
                // (`Deref::deref` takes `&self`: a moved operand never goes into
                // it. A move the census files under "deref" is into the call
                // around a sibling operand's deref coercion, `s1 + &s2`, and
                // reads as that move, checked below. intJ.)
                "deref" if arg(1) == "move" => true,
                "deref" => any(&lc, &["referent", "points to", "contents", "deref", "*"]),
                _ => false,
            } && match arg(1) {
                "copy" => any(&lc, &["cop", "receives", "gives"]),
                "move" => any(&lc, &["mov", "receives", "gives"]),
                _ => any(&lc, &["borrow", "reference"]),
            }
        }
        "transport_clause" => {
            let how = match arg(0) {
                "copy" => "copy", "move" => "move", "receipt" => "receives",
                "return" => "returned", "argument" => "passed", "shared" => "shared reference", "mut" => "mutable reference",
                "constant" => "constant", "carried" => "travels with", "holds" => "holds", _ => return false,
            };
            // Both endpoints must occur in the same clause. An unrelated
            // neighbour that merely mentions the destination is not a fold.
            text.split(" || ").flat_map(|mark| mark.split(" | ")).any(|clause| {
                let clause = clause.trim_start_matches("• ").trim_end_matches('.');
                if how=="move" && clause.ends_with(&format!(" ({}) is moved to {}", arg(1), arg(2)))
                    && (clause.starts_with("Part of ") || clause.contains(" path: Part of ") || clause.contains(": Part of ")) {return true;}
                if how == "move" {
                    if let Some((v, base)) = arg(1).strip_prefix("the ").and_then(|x| x.split_once(" payload of ")) {
                        let words = format!("Part of {base} (the {v} payload) moves to {}",arg(2));
                        if clause == words || clause.ends_with(&format!(" path: {words}")) || clause.ends_with(&format!(": {words}")) {return true;}
                    }
                }
                // A complete move states the receipt at that destination.
                if how == "receives" && (clause == format!("Move from {} to {}", arg(1), arg(2))
                    || clause.ends_with(&format!(": Move from {} to {}", arg(1), arg(2)))) { return true; }
                if matches!(how, "move" | "receives") {
                    if let (Some(call), Some((ctor, name))) = (arg(1).strip_prefix("the value returned by "),
                        arg(2).strip_prefix("the ").and_then(|s| s.split_once(" payload of "))) {
                        if clause == format!("The result of {call} moves into {name}'s {ctor} payload") { return true; }
                    }
                }
                // The two operands are stated in field order. Verify
                // their position and mode as well as the source.
                if let Some((i, rest)) = arg(2).strip_prefix("field ").and_then(|s| s.split_once(" of the ")) {
                    if let Some((v, name)) = rest.split_once(" payload of ") {
                        if let Some((number, call)) = clause.strip_prefix(&format!("Rust builds {name}'s {v} by copying "))
                            .and_then(|s| s.split_once(" and moving the result of ")) {
                            return match (i,how) {
                                ("0","copy") => number == arg(1),
                                ("1","move"|"receives") => arg(1) == format!("the value returned by {call}"),
                                _ => false,
                            };
                        }
                    }
                }
                // For a positional variant, insist on the exact field of
                // that binding and the exact constant at that position.
                if how == "copy" {
                    if let Some((i, rest)) = arg(2).strip_prefix("field ").and_then(|s| s.split_once(" of the ")) {
                        if let (Ok(i), Some((v, name))) = (i.parse::<usize>(), rest.split_once(" payload of ")) {
                            if clause.strip_prefix(&format!("{name} receives {v}("))
                                .and_then(|s| s.strip_suffix(") by copying its fields"))
                                .and_then(|s| s.split(", ").nth(i)) == Some(arg(1)) { return true; }
                        }
                    }
                }
                clause.to_lowercase().contains(how) && names(clause, arg(1)) && names(clause, arg(2))
            })
        }
        "name" => name(arg(0)),
        // fx9 (D23): the arm's binding, or the construct that holds the
        // scrutinee's loan where the binding doesn't yet (`the match`).
        "holder_name" => name(arg(0)) || lc.contains(&arg(1).to_lowercase()),
        "names_all" => args.iter().all(|a| name(a)),
        "names_any" => args.iter().any(|a| name(a)),
        // A destination's dot: it takes the moved value, the copy, the loan.
        "received" => match arg(0) {
            "copy" => any(&lc, &["cop"]),
            "borrow" => any(&lc, &["borrow", "reference", "refers"]),
            _ => any(&lc, &["move", "ownership", "receives", "is given", "acquires"]),
        },
        "part" => {
            let p = arg(0);
            match p {
                "<payload>" => any(&lc, &["payload", "inside", "contents", "some(", "ok(", "err(", "field", "value in", "variant"]),
                _ if p.starts_with('*') => names(text, p) || any(&lc, &["points to", "pointed to by", "referent", "pointee", "contents", "through", "behind"]),
                _ => names(text, p) || p.rsplit_once('.').is_some_and(|(_, f)| names(text, f)) || p.split('[').next().is_some_and(|b| b != p && text.contains(&format!("{b}["))),
            }
        }
        "resource" => any(&lc, &["resource", "ownership", "owns", "owner"]),
        "value" => any(&lc, &["value", "holds", "owns", "owner", "cop", "closure", "reference",
            "immutably borrows", "mutably borrows", "is a mutable borrow from the caller", "is an immutable borrow from the caller"]),
        "reference" => (if arg(0) == "mut" { says_mutable(&lc) } else { says_shared(&lc) }) && any(&lc, &["reference", "borrow", "refers"]),
        "reference_any" => any(&lc, &["reference", "borrow", "refers"]),
        "usable" => usable(&lc, arg(0)),
        "maybe_why" => match arg(0) {
            "checked" => any(&lc, &["borrow checker", "checked", "imaginary"]),
            "unassigned" => any(&lc, &["assigned", "uninitiali", "no value", "initialized", "not given", "unset"]),
            // ("moves" states it too: "both skipped assignments and moves",
            // C028; not "removed".)
            _ => lc.match_indices("move").any(|(i, _)| !lc[..i].ends_with("re")),
        },
        // D53: a loan's end, on its lender's or holder's mark: the borrow
        // ends, or the holder's last use, or that it is never used.
        "loan_end" => any(&lc, &["no longer", " ends", "ended", "is over", "can be used again", "isn't borrowed",
            "last use", "last time", "stops using", "isn't used", "never used", "doesn't use it again", "does not use it again"]),
        // D53, D14: a caller's loan in the callee: its holder stops using it
        // (or never does), and the caller's borrow goes on.
        "caller_hold_end" => lc.contains("caller") && any(&lc, &["last use", "last time", "stops using", "isn't used", "not used", "never used", "doesn't use"]),
        // D53: a parameter's value (or a part of it) comes from the caller.
        "from_caller" => lc.contains("caller"),
        "moved" => lc.match_indices("move").any(|(i, _)| !lc[..i].ends_with("re")) || lc.contains("consumes "),
        "copied" => any(&lc, &["copy", "copied", "copies"]),
        "result" => any(&lc, &["return", "result", "receives", "move", "cop", "given"]),
        "successful_result" => any(&lc, &["payload", "successful", "continue value", "result", "returns", "returned by"]),
        "moved_or_ref" => any(&lc, &["move", "cop", "reference", "borrow"]),
        "borrowed" => (if arg(0) == "mut" { says_mutable(&lc) } else { says_shared(&lc) }) && any(&lc, &["borrow", "lend", "lent", "reference", "shared"]),
        "released" => any(&lc, &["no longer", "ends", "ended", "released", "stops", "is over", "returns", "can be used again", "isn't borrowed"]),
        "still_borrowed" => any(&lc, &["still", "stays", "remains", "continues", "keeps", "goes on", "constrains this loan"]),
        "last_use" => any(&lc, &["last use", "last used"]),
        "holder_last_use" => any(&lc, &["last use", "last time", "stops using"]),
        "drop_outcome" => {
            // A normal destructor cannot discharge an unwind requirement (or
            // vice versa). Inspect the route-qualified clause itself. (The
            // subject's label is kept whole: a closure's `move || value`
            // is no clause separator.)
            const LABEL: &str = "\u{0}label\u{0}";
            let guarded = if arg(2).contains(" | ") || arg(2).contains(" || ") { text.replace(arg(2), LABEL) } else { text.to_owned() };
            let routed = guarded.split(" || ").flat_map(|t| t.split(" | ")).filter(|clause| {
                // (A call that never returns states its cleanup as the
                // panic's: "As the panic unwinds, s goes out of scope here".)
                let lc = clause.to_lowercase();
                let unwind = lc.contains("if this operation unwinds") || lc.contains("as the panic unwinds");
                (arg(1) == "unwind") == unwind
            }).collect::<Vec<_>>().join(" | ").replace(LABEL, arg(2));
            let lc = routed.to_lowercase();
            let remaining_scope = arg(2).is_empty() && arg(0) == "drops_rest"
                && any(&lc, &["partially moved", "partly moved"]) && lc.contains(" is dropped");
            (arg(2).is_empty() || names(&routed, arg(2))) && (dropped(&lc, arg(0)) || remaining_scope)
                && (arg(3) != "box" || lc.contains("allocation") && lc.contains("freed"))
        },
        "end_reason" => args.iter().any(|a| a.split_once(':').is_some_and(|(kind, name)|
            states(if kind == "call" { "call_end" } else { "last_use_of" }, &[name.to_owned()], text))),
        // (fubatch2 item 2: a loan in one field of a tuple kept while
        // another part of the tuple is used.)
        "tuple_whole" => clauses(text).any(|c| names(c, arg(0)) && c.to_lowercase().contains("as a whole")
            && c.to_lowercase().contains("borrow checker")),
        "last_use_of" => clauses(text).any(|c| names(c, arg(0))
            && any(&c.to_lowercase(), &["last use", "last time", "stops using"]))
            || names(text, arg(0)) && any(&lc, &["this is the last use", "this is its last use"]),
        "unused_holder" => clauses(text).any(|c| names(c, arg(0))
            && any(&c.to_lowercase(), &["unused", "never used", "not used", "isn't used", "no use",
                "no one reads the new reference in ",
                // (A replaced reference: "nothing uses this borrow after that", gd2.)
                "nothing uses this borrow",
                // (The holder's end said by its last use: "m2 doesn't use it again", C09/C24.)
                "doesn't use it again", "doesn't use this borrow again", "does not use it again"])),
        // (An operator the student wrote is "evaluated", not "returns", D19.)
        "call_end" => clauses(text).any(|c| names(c, arg(0)) && (c.to_lowercase().contains("return") || c.contains("has been evaluated"))
            && states("released", &[], c)),
        // (The region holder's own last use is that reason, M28.)
        "region_end" => names(text, arg(0)) && any(&lc, &["lifetime", "borrow checker"])
            && any(&lc, &["last use", "until", "kept"]) || states("last_use_of", args, text),
        "returned_loan" => lc.contains("caller") && any(&lc, &["returned", "passes", "return"])
            && states("still_borrowed", &[], text),
        "continuing_holder" => clauses(text).any(|c| names(c, arg(0)) && states("still_borrowed", &[], c)),
        "dropped" => dropped(&lc, arg(0)),
        "temp_dropped" => any(&lc, &["temporar"]) && any(&lc, &["drop", "freed"]),
        // (A value "dropped here" is not the binding leaving its scope: a
        // drop also happens at a reassignment, P002.)
        "scope_end" => any(&lc, &["out of scope", "scope ends", "end of its scope", "scope end", "its scope"]),
        "exit_path" => any(&lc, &["if the", "on the path", "path", "through the", "early", "exit", "`?`", "break", "return", "continue"]),
        "path" => names(&lc, &arg(0).to_lowercase()) || any(&lc, &["path", "branch", "arm", "case"]),
        "end_path" => clauses_keeping(text, args).iter().any(|c| states("exact_path", args, c)
            && (states("released", &[], c) || states("still_borrowed", &[], c))),
        "exact_path" => clauses_keeping(text, args).iter().any(|c| {
            if let Some(label) = c.strip_prefix("Start of the ").or_else(|| c.strip_prefix("End of the "))
                .and_then(|s| s.trim_end_matches('.').strip_suffix(" arm").or_else(|| s.trim_end_matches('.').strip_suffix(" branch"))) {
                return matches!(args, [only] if label == only || label == "wildcard" && *only == "_");
            }
            if let Some(label) = c.strip_prefix("Entering ").or_else(|| c.strip_prefix("Leaving ")) {
                return matches!(args, [only] if label == only || label.strip_suffix('.') == Some(only));
            }
            let c = c.to_lowercase();
            // The path must be identified, not merely called a branch.
            any(&c, &["path", "branch", "arm", "case", "if ", "when "])
                && args.iter().all(|a| names(&c, &a.to_lowercase()))
        }),
        "boolean_path" => clauses(text).any(|c| {
            let lc = c.to_lowercase();
            names(c, arg(0)) && (lc.contains(&format!("{} is {}", arg(0).to_lowercase(), arg(1)))
                || lc.contains(&format!("{} == {}", arg(0).to_lowercase(), arg(1)))
                || arg(1) == "true" && lc.contains(&format!("if {}:", arg(0).to_lowercase()))
                || arg(1) == "false" && lc.contains(&format!("if !{}", arg(0).to_lowercase())))
        }),
        "write" => {
            let v = arg(0);
            (any(&lc, &["through", "points to", "referent"]) || text.contains(&format!("*{v}")))
                && any(&lc, &["chang", "modif", "writ", "assign", "stor", "updat", "replac", "set ", "increment", "add"])
        }
        "new_value" => any(&lc, &["new", "again", "reassign", "assigned", "acquires", "replac", "gets", "receives", "now holds", "another", "now refers"]),
        "join_why" => any(&lc, &["because", "since", "so ", "branch", "path", "arm", "returned", "either", "both", "whichever", "one of", "if "]),
        "never_runs" => any(&lc, &["never runs", "never executes", "never run", "unreachable", "can't be reached", "is never reached", "isn't reached",
            "doesn't run", "never happens", "never reaches", "dead code", "never get", "never returns"]),
        "one_pass" => any(&lc, &["one pass", "each pass", "every pass", "many times", "each iteration", "per iteration", "every iteration"]),
        "checked" => match arg(0) {
            "let_else" => any(&lc, &["only if the pattern matches", "pattern matches", "if the pattern", "doesn't match", "does not match"]),
            _ => any(&lc, &["borrow checker", "checked", "never runs", "imaginary", "never reaches"]),
        },
        "box_freed" => any(&lc, &["allocation", "freed", "heap", "box"]),
        // (S1: `place_wording` names a dereference after words "the value
        // pointed to by …".)
        "pointee" => any(&lc, &["points to", "pointed to by", "referent", "pointee", "through"]) || text.contains(&format!("*{}", arg(0))),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Forbidden claims.
// ---------------------------------------------------------------------------

/// The text after each whole-name occurrence of `name`, up to the end of
/// its sentence or clause.
fn after_name<'t>(text: &'t str, name: &str, whole_place: bool) -> Vec<&'t str> {
    let mut out = Vec::new();
    if name.is_empty() { return out; }
    // (lfH: the place in any of its spellings, `(*y)` or `*y`.)
    for name in spellings(name) {
        for (i, _) in text.match_indices(name.as_str()) {
            let before = text[..i].chars().next_back();
            if before.is_some_and(|c| ident(c) || whole_place && matches!(c, '.' | '*')) { continue; }
            let rest = &text[i + name.len()..];
            if rest.chars().next().is_some_and(ident) { continue; }
            let end = rest.find(['.', ';', '|', '(']).unwrap_or(rest.len());
            out.push(&rest[..end]);
        }
    }
    out
}

/// Conditions apply to their own clause, never to an unrelated sentence on
/// a combined dot. A dotted place name is not a sentence boundary.
fn clauses(text: &str) -> impl Iterator<Item = &str> {
    text.split(". ").flat_map(|s| s.split(['|', '•'])).map(str::trim).filter(|s| !s.is_empty())
}

/// `clauses`, keeping whole any of `labels` that contains a separator: an
/// or-pattern arm's label (`"hi" | "ab"`) is one path, not two clauses.
fn clauses_keeping(text: &str, labels: &[String]) -> Vec<String> {
    let kept: Vec<&String> = labels.iter().filter(|l| l.contains(['|', '•']) || l.contains(". ")).collect();
    let mut guarded = text.to_owned();
    for (i, label) in kept.iter().enumerate() { guarded = guarded.replace(label.as_str(), &format!("\u{0}{i}\u{0}")); }
    clauses(&guarded).map(|c| kept.iter().enumerate()
        .fold(c.to_owned(), |c, (i, label)| c.replace(&format!("\u{0}{i}\u{0}"), label))).collect()
}

fn conditioned(text: &str) -> bool {
    let lc = text.to_lowercase();
    lc.starts_with("if ") || lc.starts_with("on ") || lc.starts_with("when ")
        || lc.starts_with("after ") || lc.starts_with("before ")
        || any(&lc, &["only if", "if it still", "if still", "on this path", "on the ", "may ", "might ", "would "])
}

/// Whether `text` makes the forbidden claim `fact`: the evidence if so.
pub fn claims(fact: &str, args: &[String], text: &str) -> Option<String> {
    let lc = text.to_lowercase();
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    let found = |w: &str| lc.contains(w).then(|| w.to_owned());
    let first = |ws: &[&str]| ws.iter().find_map(|w| found(w));
    let subject = |starts: &[&str]| after_name(text, arg(0), false).into_iter().find_map(|rest| {
        starts.iter().find(|s| rest.starts_with(*s)).map(|s| format!("{}{}", arg(0), s))
    });
    match fact {
        "released_as_fact" => (states("released", &[], text)
            && !any(&lc, &["stays borrowed", "still borrowed", "loan continues", "borrow continues", "borrow checker keeps"])) .then(|| text.to_owned()),
        "premature_binding" => clauses(text).find_map(|c| {
            let subject = if c.starts_with("On ") { c.split_once(": ").map_or(c, |(_, rest)| rest) } else { c };
            let lc = subject.to_lowercase();
            (subject.strip_prefix(arg(0)).is_some_and(|rest| !rest.chars().next().is_some_and(ident))
                && any(&lc, &[" acquires ownership", " is given", " now holds", " takes ownership", "'s resource is moved", "'s value is copied", " is bound", " receives", " owns ", " holds ", " is the owner"]))
                .then(|| c.to_owned())
        }),
        "inside_whole" => found(&format!("value inside {}", arg(0).to_lowercase())),
        "invented_payload_field" => found(&format!("field 0 of the {} payload", arg(0).to_lowercase())),
        "slot_borrow" => clauses(text).find(|c| c.starts_with(&format!("{} is ", arg(0)))
            && !any(c, &["no longer", "not ", "isn't"])
            && (args.len() == 1 || args[1..].iter().any(|holder| names(c, holder)))
            && any(c, &["immutably borrowed", "mutably borrowed"])) .map(str::to_owned),
        "shared_lend" => subject(&[" is immutably borrowed", "'s resource is immutably borrowed"]),
        "borrowed_resource" => first(&["borrows a resource", "borrows the resource"]),
        "referent_resource" => first(&[&format!("resource {} points to", arg(0).to_lowercase()),
            &format!("{}'s resource", arg(0).to_lowercase())]),
        "definite_contents" => clauses(text).find(|c| {
            let lc = c.to_lowercase();
            c.starts_with(arg(0)) && !conditioned(c) && !any(&lc, &["can refer", "borrow checker", "keeps", "stays", "may refer"])
                && any(&lc, &[" contains a reference", " holds a reference to ", " stores a reference to ", "that borrows from", "that immutably borrows", "that mutably borrows"])
                && (arg(1) != "alternatives" || lc.contains(" and "))
        }).map(str::to_owned),
        "borrowed_state" => subject(&["'s resource is immutably borrowed", "'s resource is mutably borrowed", "'s resource is being shared",
            " is immutably borrowed", " is mutably borrowed"]),
        "capture_count" => text.split_whitespace().collect::<Vec<_>>().windows(3).find_map(|w| {
            (w[1] == "captured" && w[2].starts_with("value")).then(|| w[0].parse::<usize>().ok()).flatten()
                .filter(|n| Some(*n) != arg(0).parse().ok()).map(|n| format!("{n} captured values (compiler: {})", arg(0)))
        }),
        "unconditional_return" => clauses(text).find(|c| !conditioned(c)
            && c.contains(&format!("reference from {} is returned", arg(0)))).map(str::to_owned),
        "unconditional_drop" => text.split(['|', '•']).map(str::trim).filter(|c| !conditioned(c))
            .flat_map(clauses).find(|c| c.contains(&format!("{}'s resource is dropped", arg(0)))
                || c.contains(&format!("{}'s value is dropped", arg(0)))
                || c.starts_with("Its resource is dropped") || c.starts_with("Its value is dropped")) .map(str::to_owned),
        "unguarded_old_drop" => clauses(text).find(|c| !conditioned(c)
            && any(&c.to_lowercase(), &["previous resource is dropped", "previous value is dropped", "old value is dropped", "old resource is dropped"])) .map(str::to_owned),
        "unconditional_scope" => clauses(text).find(|c| !conditioned(c)
            && c.starts_with(&format!("{} goes out of scope", arg(0)))).map(str::to_owned),
        "unrestricted" => clauses(text).find(|c| {
            let lc = c.to_lowercase();
            !any(&lc, &["but still", "another loan", "still borrowed", "stays borrowed", "until "])
                && (c.starts_with(arg(0)) && any(&lc, &[" is no longer immutably borrowed", " is no longer mutably borrowed", "'s resource is no longer", " can be used again"])
                    || lc.contains("no remaining restriction"))
        }).map(str::to_owned),
        "aggregate_copy" => subject(&[" is given a copy of", " holds a copy of", " is a copy of"]),
        "definite_join" => clauses(text).find(|c| !any(&c.to_lowercase(), &["not ", "isn't", "may ", "might "])
            && any(&c.to_lowercase(), &["on all branches", "in all branches", "all branches above"])).map(str::to_owned),
        "moved_reference_result" => (lc.starts_with("move ") || lc.contains("caller receives the mutable reference")).then(|| text.to_owned()),
        "whole_call_result" => (any(&lc, &["value returned by", "value that", "value "]) && lc.contains("returns")
            && !any(&lc, &["payload", "field", "element", "subslice", "[", "points to", "pointed to", "referent"])) .then(|| text.to_owned()),
        "mir_name" => {
            let words: Vec<&str> = text.split(|c: char| !ident(c)).collect();
            // (The model spells a compiler place `%5` (`synthetic_name`),
            // which no binding can be. A word `_5` is a MIR local too,
            // unless it is one of the args: the body's own bindings spelled
            // like one, `let _0 = …`, CR20.)
            text.match_indices('%').find(|(i, _)| text[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
                .map(|(i, _)| text[i..].split(|c: char| c != '%' && !c.is_ascii_digit()).next().unwrap_or("%").to_owned())
                .or_else(|| words.iter().find(|w| (w.starts_with('_') && w.len() > 1 && w[1..].chars().all(|c| c.is_ascii_digit()) && !args.iter().any(|a| a == *w))
                    || (w.starts_with("bb") && w.len() > 2 && w[2..].chars().all(|c| c.is_ascii_digit()))).map(|w| (*w).to_owned()))
                .or_else(|| [" as Some)", " as Ok)", " as Err)", " as None)", "<return>", "<temp>"].iter().find(|p| text.contains(*p)).map(|p| (*p).to_owned()))
        }
        "later_row" => {
            let last: usize = arg(0).parse().unwrap_or(usize::MAX);
            // (D58.1: a statement about another row on the nearest mark
            // says so, "At L<n>: …" up to the mark's next sentence of that
            // kind or its next line: what it names is no claim about the
            // mark's own row.)
            let elsewhere: Vec<(usize, usize)> = text.match_indices("At L").filter(|(i, _)| *i == 0 || [". ", "• ", "| "].iter().any(|p| text[..*i].ends_with(p)))
                .map(|(i, m)| {
                    let rest = &text[i + m.len()..];
                    (i, i + m.len() + [". At L", ". Inside ", " | "].iter().filter_map(|n| rest.find(n)).min().unwrap_or(rest.len()))
                }).collect();
            let mut found = None;
            for (i, _) in text.match_indices('L') {
                if text[..i].chars().next_back().is_some_and(ident) { continue; }
                if elsewhere.iter().any(|&(a, b)| (a..b).contains(&i)) { continue; }
                let digits: String = text[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
                let Ok(n) = digits.parse::<usize>() else { continue };
                let ctx = text[..i].to_lowercase();
                // (an exit named as a path condition, or a past row;
                // txfix14: a path named by the `?` it returns early at, "On
                // the early-return `?` at L14 path: …", as G3 names it)
                if n > last && !ctx.ends_with("through the `break` at ") && !ctx.ends_with("through the `return` at ")
                    && !ctx.ends_with("through the `continue` at ") && !ctx.ends_with("used at ")
                    && !ctx.ends_with("early-return `?` at ") {
                    found = Some(format!("L{n}"));
                }
            }
            found
        }
        "owner_word" => subject(&[" is the owner", " owns", " is still the owner", " remains the owner", " acquires ownership"]),
        "resource_word" => subject(&["'s resource", " is the owner of the resource", " owns a resource", " owns the resource",
            " acquires ownership of a resource", " acquires ownership of the resource", " acquires ownership of a new resource",
            " goes out of scope. Its resource", "'s previous resource"]),
        "resource_any" => found("resource"),
        "copyable_word" => subject(&[" holds a copyable", " is bound to a copyable", " is copyable", "'s copyable", " is a copyable", " holds a copy"]),
        "drop_word" => after_name(text, arg(0), true).into_iter().find_map(|rest|
            [" is dropped", "'s resource is dropped", "'s value is dropped", " goes out of scope. Its resource is dropped",
             " goes out of scope and is dropped", " goes out of scope. Its value is dropped"].iter()
                .find(|s| rest.starts_with(*s)).map(|s| format!("{}{}", arg(0), s))),
        "reassign_word" => subject(&[" acquires ownership of a new", " gets a new", " is assigned a new", " is reassigned", " is given a new"])
            .or_else(|| first(&["replacement is stored", "previous resource is dropped", "previous value is dropped", "old value is dropped"])),
        // (`r` itself as the subject: not `*r` or a field `x.r`.)
        // (Not "An element of grid is …": the subject is the part.)
        "reassign_self" => text.match_indices(arg(0)).filter(|(i, _)| !text[..*i].chars().next_back().is_some_and(|c| ident(c) || c == '*' || c == '.')
                && !text[..*i].ends_with(" of ")
                && !text[*i + arg(0).len()..].chars().next().is_some_and(|c| ident(c) || c == '.' || c == '['))
            .find_map(|(i, _)| {
                let rest = &text[i + arg(0).len()..];
                [" acquires ownership of a new", " gets a new", " is assigned a new", " is reassigned", " is given a new"].iter()
                    .find(|s| rest.starts_with(*s)).map(|s| format!("{}{}", arg(0), s))
            }),
        "prev_dropped" => first(&["previous resource is dropped", "old value is dropped", "old resource is dropped", "previous value is dropped"]),
        // (D5's false claim is the drop flag as "nothing above moved it"
        // alone. "If the loop assigned it or no branch above moved it"
        // names the assignment that sets the flag again.)
        "nothing_above" => first(&["no branch above moved", "nothing above moved", "only if no branch above"])
            .filter(|_| !lc.contains("assigned it or no branch above moved it")),
        "not_moved_in_branches" => first(&["isn't moved in any of the branches", "not moved in any of the branches", "wasn't moved in any"]),
        // (not "Part of p's resource is moved", nor "*b's resource": the
        // part named)
        "whole_move" => text.match_indices(arg(0)).filter(|(i, _)| !text[..*i].chars().next_back().is_some_and(|c| ident(c) || c == '*' || c == '.')
                && !text[*i + arg(0).len()..].chars().next().is_some_and(|c| ident(c) || c == '.' || c == '['))
            .filter(|(i, _)| !text[..*i].to_lowercase().ends_with("part of "))
            // (Nor "the Some payload of o was moved": the payload is the subject.)
            .filter(|(i, _)| !text[..*i].ends_with(" of "))
            // (Nor "A value inside x was moved out": a part is, F27.)
            .filter(|(i, _)| !text[..*i].ends_with(" inside ") && !text[..*i].ends_with(" within "))
            .find_map(|(i, _)| {
                let rest = &text[i + arg(0).len()..];
                ["'s resource is moved", " is moved", "'s value is moved", " moves", " was moved"].iter()
                    .find(|s| rest.starts_with(*s)).map(|s| format!("{}{}", arg(0), s))
            }),
        "moved_as_fact" => (states("moved", &[], text) && !any(&lc, &["never runs", "checked", "imaginary", "would", "never reach"])).then(|| "moved".to_owned()),
        "borrow_ends" => text.split(['•', '|']).find_map(|clause| {
            let allowed = args.iter().skip(1).map(|p| clean(&clean(p))).any(|qualifier| {
                if let Some(lender) = qualifier.strip_prefix("loan:") {
                    // (A note ends with its sentence's period, D20.)
                    let end = clause.trim().trim_end_matches('.');
                    end.ends_with(&format!("; this is the borrow of {lender}"))
                        || end.ends_with(&format!("; the borrow checker tracks a borrow of {lender} here"))
                } else { clause.trim_start().starts_with(qualifier.trim()) }
            });
            if allowed { return None; }
            after_name(clause, arg(0), true).into_iter().find(|rest| rest.starts_with("'s") && rest.contains("borrow") && rest.contains(" ends"))
                .map(|rest| format!("{}{}", arg(0), rest))
        })
        // (A mark that says the loan goes on past an end that is a plain end,
        // F06/F21, is blamed on that continuation clause, not on the true
        // "r's immutable borrow ends" beside it.)
        .map(|found| match text.find("does not establish unrestricted access on the continuation") {
            Some(i) => text[i..].split('.').next().map(|c| format!("This local loan end {c}")).unwrap_or(found),
            None => found,
        }),
        "hedge" => text.match_indices("f ").find_map(|(i, _)| {
            let start = text[..i].ends_with('I') || text[..i].ends_with('i');
            let rest = &text[i + 2..];
            let word: String = rest.chars().take_while(|c| ident(*c) || *c == '.').collect();
            (start && !word.is_empty() && rest[word.len()..].starts_with(" holds")).then(|| format!("if {word} holds"))
        }),
        // (A present claim: not "… is dropped when s goes out of scope",
        // which says what happens at the scope end, later.)
        "out_of_scope" => (!arg(0).is_empty()).then(|| text.match_indices(arg(0)).find(|(i, _)|
                !text[..*i].chars().next_back().is_some_and(ident)
                && text[*i + arg(0).len()..].starts_with(" goes out of scope")
                && !text[..*i].ends_with("when ") && !text[..*i].ends_with("until ")))
            .flatten().map(|_| format!("{} goes out of scope", arg(0))),
        "never_assigned" => ["never assigned", "never been assigned", "was never given"].iter().find_map(|phrase| {
            lc.match_indices(phrase).find_map(|(i, _)| {
                let clause = lc[..i].rsplit(['.', '|']).next().unwrap_or_default();
                // A mixed join can have both a moved predecessor and an
                // unassigned predecessor. This is not a whole-binding claim.
                // (Nor "if s is never assigned again": a later write that may
                // not happen, not a binding that never had a value, mf7.)
                let again = lc[i + phrase.len()..].starts_with(" again");
                (!clause.contains("some paths") && !again).then(|| (*phrase).to_owned())
            })
        }),
        // A constant's synthetic record is no loan: no clause names it as
        // borrowed, lent or a loan (c6_10).
        "constant_loan" => clauses(text).find(|c| {
            let lc = c.to_lowercase();
            args.iter().any(|k| if k.starts_with('"') || k.starts_with('\'') { c.contains(k.as_str()) } else { names(c, k) })
                && any(&lc, &["borrow", "lend", "lent", "loan"])
        }).map(str::to_owned),
        // G1: an enum-typed place has no fields (`o.0` for `Some`'s payload
        // is E0609). A method call (`o.as_ref()`) is source, and so is a
        // method named as D17 writes a callee, without its arguments
        // ("returned by x.is_some"): only a positional field is one.
        "enum_field" => args.iter().find_map(|path| text.match_indices(&format!("{path}.")).find_map(|(i, m)| {
            if text[..i].chars().next_back().is_some_and(|c| ident(c) || c == '.') { return None; }
            let rest = &text[i + m.len()..];
            let field: String = rest.chars().take_while(|c| ident(*c)).collect();
            (!field.is_empty() && field.chars().all(|c| c.is_ascii_digit()) && !rest[field.len()..].starts_with('(')).then(|| format!("{path}.{field}"))
        })),
        // A store through a reference: the value goes to the referent, not
        // the reference slot (S059: "moved to pp" for `**pp = s4`).
        "moved_to_slot" => ["moved to ", "moves to ", "moved into "].iter().find_map(|w| text.match_indices(&format!("{w}{}", arg(0))).find_map(|(i, m)| {
            let after = text[i + m.len()..].chars().next();
            (!after.is_some_and(|c| ident(c) || c == '.' || c == '[')).then(|| m.to_owned())
        })),
        "write_misread" => first(&["(moved from"])
            .or_else(|| subject(&[" is given a copy", " is borrowed here"]))
            // Compiler evidence may identify a separate binding on this
            // combined dot. Its holder clause does not describe the store.
            .or_else(|| (arg(1) != "binding").then(|| subject(&[" mutably borrows", " immutably borrows"])).flatten()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Judging a figure.
// ---------------------------------------------------------------------------

/// One mark (or census item) judged: which facts it was asked for and
/// which it didn't state, and which forbidden claims it made.
#[derive(Clone, Debug)]
pub struct Judged {
    pub fixture: String,
    pub elem: String,
    pub var: String,
    pub line: usize,
    pub line_end: Option<usize>,
    pub kinds: Vec<String>,
    pub text: String,
    /// (rule, kind, fact, args)
    pub required: Vec<(String, String, String, Vec<String>)>,
    pub missing: Vec<(String, String, String, Vec<String>)>,
    pub forbidden: Vec<(String, String, String, String)>,
    pub info: Vec<String>,
}

fn req_of(v: &serde_json::Value) -> (String, String, String, Vec<String>) {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    (s("rule"), s("kind"), s("fact"), v["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect())
}

/// How a record and an SVG element are matched: the attributes the SVG
/// carries (a stroke drawn as a group has no `data-hash`, so none is used).
fn key(elem: &str, var: &str, to: &str, line: usize, end: Option<usize>, detail: &str, leg: Option<&str>) -> String {
    let to = if matches!(to, "the caller" | "Caller") { "caller" } else { to };
    match elem {
        "arrow" => format!("arrow|{var}|{to}|{line}"),
        "dot" | "stop_bar" | "bracket" => format!("{elem}|{var}|{line}|{}|{detail}", end.map_or(String::new(), |e| e.to_string())),
        _ => format!("{elem}|{var}|{line}|{}|{detail}|{}", end.map_or(String::new(), |e| e.to_string()), leg.unwrap_or("")),
    }
}

/// Judges one figure: its timeline SVG against the plugin's contract
/// records.
pub fn check(fixture: &str, svg: &str, contract: &serde_json::Value) -> Vec<Judged> {
    let marks = svg_marks(svg);
    let stmt_lines = svg_statements(svg);
    // (D43: the calls' own marks, logos and icons, by line: where a call's
    // result passed straight into another call is stated.)
    let call_marks: Vec<(usize, String)> = roxmltree::Document::parse(svg).ok().map(|doc| doc.descendants()
        .filter(|n| matches!(n.attribute("data-rv-kind"), Some("fn" | "call")))
        .filter_map(|n| Some((n.attribute("data-rv-line")?.parse().ok()?, clean(n.attribute("data-tooltip-text")?)))).collect()).unwrap_or_default();
    // D46: every tooltip element, calls' marks included, by (kind, var,
    // line, end): where a statement with no mark of its own on its row went
    // (a census item's `home`).
    let all: Vec<(String, String, usize, Option<usize>, String)> = roxmltree::Document::parse(svg).ok().map(|doc| doc.descendants()
        .filter_map(|n| Some((n.attribute("data-rv-kind")?.to_owned(), n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")).unwrap_or("").to_owned(),
            n.attribute("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0), n.attribute("data-rv-line-end").and_then(|l| l.parse().ok()),
            clean(n.attribute("data-tooltip-text")?)))).collect()).unwrap_or_default();
    let home_text = |h: &serde_json::Value| -> Option<String> {
        let (elem, var, line) = (h["elem"].as_str()?, h["var"].as_str().unwrap_or(""), h["line"].as_u64()? as usize);
        // (D46.4: a call's logo on another row states the statement's line's
        // statements as "At L<at>: …": only that line's count. D58.1: so
        // does another row's mark of its function; a caller's ƒ states a
        // function's that draws nothing as "Inside <f>: …".)
        let at = match h["inside"].as_str() {
            Some(f) => Some(format!("Inside {f}:")),
            None => h["at"].as_u64().map(|a| format!("At L{a}:")),
        };
        let texts: Vec<String> = all.iter().filter(|(k, v, l, e, _)| match elem {
            // (A call's icon or logo on the row: any one there.)
            "fn" | "call" => matches!(k.as_str(), "fn" | "call") && *l == line && (var.is_empty() || v == var),
            "line" => matches!(k.as_str(), "line" | "branch_line") && v == var && *l <= line && e.map_or(*l == line, |e| line < e.max(*l + 1)),
            _ => k == elem && v == var && *l == line,
        }).map(|(_, _, _, _, t)| match &at {
            Some(at) => t.match_indices(at.as_str()).map(|(i, _)| {
                let rest = &t[i..];
                let tail = &rest[at.len()..];
                [". At L", ". Inside "].iter().filter_map(|next| tail.find(next)).min().map_or(rest, |end| &rest[..at.len() + end])
            }).collect::<Vec<_>>().join(" | "),
            None => t.clone(),
        }).filter(|t| !t.is_empty()).collect();
        (!texts.is_empty()).then(|| texts.join(" || "))
    };
    // S5e: the final SVG's statements carrying any of `tags` (`data-rv-stmt`),
    // wherever the drawing put them: where a statement went is found here,
    // never taken from a renderer record.
    let tagged_text = |tags: &[String]| -> Option<String> {
        let mut seen = BTreeSet::new();
        let texts: Vec<&str> = stmt_lines.iter().filter(|l| l.tokens.iter().any(|t| tags.contains(t)))
            .map(|l| l.text.as_str()).filter(|t| seen.insert(*t)).collect();
        (!texts.is_empty()).then(|| texts.join(" || "))
    };
    let tags_of = |v: &serde_json::Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect() };
    // S5e: what the final SVG declares it left out on purpose, by tag
    // (`data-rv-unplaced`: no home, D46.4, or implied by a caller's mark,
    // D58.4). A census item's `no_home` limitation or `omitted:implied_by`
    // disposition holds only where the SVG declares the tags it names
    // (`unplaced_by`).
    let unplaced = svg_unplaced(svg);
    let declared = |c: &serde_json::Value, implied: bool| -> bool {
        let tags = tags_of(&c["unplaced_by"]);
        !tags.is_empty() && tags.iter().all(|t| unplaced.get(t).is_some_and(|modes| !implied || modes.contains("implied")))
    };
    let limitation_of = |c: &serde_json::Value| -> Option<String> {
        c["limitation"].as_str().filter(|l| *l != "no_home" || declared(c, false)).map(str::to_owned)
    };
    let records: Vec<&serde_json::Value> = contract["marks"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
    let mut by_key: HashMap<String, Vec<&serde_json::Value>> = HashMap::new();
    for r in &records {
        let s = |k: &str| r[k].as_str().unwrap_or("").to_owned();
        let k = key(&s("elem"), &s("var"), &s("to"), r["line"].as_u64().unwrap_or(0) as usize, r["line_end"].as_u64().map(|e| e as usize),
            &s("detail"), r["leg"].as_str());
        by_key.entry(k).or_default().push(r);
    }
    // The SVG's marks pooled by key: the parts of one stroke, one dot.
    let mut groups: BTreeMap<String, Vec<&SvgMark>> = BTreeMap::new();
    for m in marks.iter().filter(|m| m.elem != "call") {
        groups.entry(key(&m.elem, &m.var, &m.to, m.line, m.line_end, &m.detail, m.leg.as_deref())).or_default().push(m);
    }
    let pooled = |ms: &[&SvgMark]| -> String {
        let mut seen = BTreeSet::new();
        ms.iter().filter(|m| seen.insert(m.text.clone())).map(|m| m.text.as_str()).collect::<Vec<_>>().join(" || ")
    };
    // G4: what an arrow or call icon at a dot, or the stroke that starts
    // there, states.
    let neighbours = |var: &str, line: usize, ownership: bool| -> String {
        marks.iter().filter(|n| match n.elem.as_str() {
            "arrow" => n.line == line && (n.var == var || n.to == var),
            "call" => n.line == line && n.var == var,
            "line" | "branch_line" => n.line == line && n.var == var && (!ownership || !n.incoming) && !n.detail.ends_with("_gray"),
            _ => false,
        }).map(|n| n.text.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" || ")
    };
    // Several records sharing one key (two strokes of a column over the
    // same rows, the second `#2` in the SVG): when the SVG has exactly
    // one id ordinal per record, record i is judged against ordinal i's
    // elements alone, not their pooled text (F031: an owner stroke before
    // a partial move and the partly-moved diagonal after it).
    let mut split: Vec<(String, Vec<&SvgMark>, Vec<&serde_json::Value>)> = Vec::new();
    for (k, ms) in &groups {
        let recs = by_key.get(k).cloned().unwrap_or_default();
        let ordinals: BTreeSet<usize> = ms.iter().map(|m| m.ordinal).collect();
        // (S5d: a record built from the final SVG names its element's
        // ordinal: each ordinal's elements are judged by their own records.)
        if ordinals.len() > 1 && !recs.is_empty() && recs.iter().all(|r| r["ordinal"].is_u64()) {
            for o in &ordinals {
                split.push((k.clone(), ms.iter().copied().filter(|m| m.ordinal == *o).collect(),
                    recs.iter().copied().filter(|r| r["ordinal"].as_u64() == Some(*o as u64)).collect()));
            }
        } else if recs.len() > 1 && ordinals.len() == recs.len() {
            for (o, r) in ordinals.iter().zip(&recs) {
                split.push((k.clone(), ms.iter().copied().filter(|m| m.ordinal == *o).collect(), vec![*r]));
            }
        } else {
            split.push((k.clone(), ms.clone(), recs));
        }
    }
    let mut out = Vec::new();
    for (_, ms, recs) in &split {
        let ms = ms.as_slice();
        let m = ms[0];
        let text = pooled(ms);
        if recs.is_empty() {
            out.push(Judged {
                fixture: fixture.to_owned(), elem: m.elem.clone(), var: m.var.clone(), line: m.line, line_end: m.line_end,
                kinds: vec!["unmatched".to_owned()], text, required: Vec::new(), missing: Vec::new(), forbidden: Vec::new(), info: Vec::new(),
            });
            continue;
        }
        let mut kinds: Vec<String> = Vec::new();
        let mut required = Vec::new();
        let mut forbid = Vec::new();
        let mut info = Vec::new();
        for r in recs {
            for kd in r["kinds"].as_array().into_iter().flatten().filter_map(|k| k.as_str()) {
                if !kinds.iter().any(|x| x == kd) { kinds.push(kd.to_owned()); }
            }
            for q in r["required"].as_array().into_iter().flatten() { let q = req_of(q); if !required.contains(&q) { required.push(q); } }
            for q in r["forbidden"].as_array().into_iter().flatten() { let q = req_of(q); if !forbid.contains(&q) { forbid.push(q); } }
            for i in r["info"].as_array().into_iter().flatten().filter_map(|i| i.as_str()) { info.push(i.to_owned()); }
        }
        let around = |ownership| if m.elem == "dot" {
            let mut t = neighbours(&m.var, m.line, ownership);
            // (A part's move: its parent's dot and stroke there, too.)
            // (and the parent's stroke just after it: "p is partly moved")
            if let Some((parent, _)) = m.var.rsplit_once('.') {
                let p = marks.iter().filter(|n| !ownership || !n.incoming).filter(|n| n.line == m.line && (n.var == parent && matches!(n.elem.as_str(), "dot" | "line" | "branch_line")
                        || n.elem == "arrow" && (n.var == parent || n.to == parent))
                        || n.var == parent && matches!(n.elem.as_str(), "line" | "branch_line") && n.line <= m.line && n.line_end.is_some_and(|e| e > m.line))
                    .map(|n| n.text.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" || ");
                t = format!("{t} || {p}");
            }
            // (A whole's dot, and its parts' columns on the row: the dot and
            // the arrows of a part with a column of its own, `pair.1`, state
            // that part's move, copy or loan, as a part's dot reads its
            // parent's, G4.)
            let part_of = |v: &str| v.strip_prefix(m.var.as_str()).is_some_and(|rest| rest.starts_with(['.', '[']));
            let parts = marks.iter().filter(|n| !ownership || !n.incoming)
                .filter(|n| n.line == m.line && (n.elem == "dot" && part_of(&n.var) || n.elem == "arrow" && (part_of(&n.var) || part_of(&n.to))))
                .map(|n| n.text.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" || ");
            if !parts.is_empty() { t = format!("{t} || {parts}"); }
            t
        } else { String::new() };
        let with_neighbours = format!("{text} || {}", around(false));
        let receipt_neighbours = format!("{text} || {}", around(true));
        // Y2: an incoming state cannot establish a new owned value at a
        // receipt. Other rule families retain their existing attribution;
        // their occurrence/endpoint judgments belong to their own tasks.
        let missing: Vec<_> = required.iter().filter(|(rule, _, fact, args)| {
            let text = if matches!(rule.as_str(), "INIT.R1" | "MOVEIN.R1") { &receipt_neighbours } else { &with_neighbours };
            !states(fact, args, text)
        }).cloned().collect();
        let forbidden: Vec<_> = forbid.iter().filter_map(|(rule, kind, fact, args)| claims(fact, args, &text).map(|e| (rule.clone(), kind.clone(), fact.clone(), e))).collect();
        // S5e (item 2, measured only): an event requirement read on just the
        // clauses tagged with its effects, against the phrase reading of the
        // mark and its neighbours. Reported, not judged.
        for r in recs {
            for (rule, tags) in r["stmts"].as_object().into_iter().flatten() {
                let tags = tags_of(tags);
                let Some((_, _, fact, args)) = required.iter().find(|q| q.0 == *rule) else { continue };
                let phrase = !missing.iter().any(|q| q.0 == *rule);
                let tagged = tagged_text(&tags).is_some_and(|t| states(fact, args, &t));
                info.push(format!("structured:{rule}:{}", match (phrase, tagged) { (true, true) => "agree", (false, false) => "agree_missing", (true, false) => "tagged_misses", (false, true) => "tagged_finds" }));
            }
        }
        out.push(Judged {
            fixture: fixture.to_owned(), elem: m.elem.clone(), var: m.var.clone(), line: m.line, line_end: m.line_end,
            kinds, text, required, missing, forbidden, info,
        });
    }
    // S5d: a record is the final SVG's own mark's (the plugin builds it from
    // that mark's `data-rv-mark` handle). One whose mark the SVG doesn't
    // show, by its key, was not drawn: each fact it requires is missing.
    let mut orphans: Vec<(&String, &Vec<&serde_json::Value>)> = by_key.iter().filter(|(k, _)| !groups.contains_key(*k)).collect();
    orphans.sort_by_key(|(k, _)| *k);
    for (_, recs) in orphans {
        for r in recs.iter().filter(|r| r["elem"].as_str() != Some("note")) {
            let s = |k: &str| r[k].as_str().unwrap_or("").to_owned();
            let required: Vec<_> = r["required"].as_array().into_iter().flatten().map(req_of).collect();
            out.push(Judged {
                fixture: fixture.to_owned(), elem: s("elem"), var: s("var"), line: r["line"].as_u64().unwrap_or(0) as usize,
                line_end: r["line_end"].as_u64().map(|e| e as usize), kinds: vec!["record_without_mark".to_owned()], text: String::new(),
                missing: required.clone(), required, forbidden: Vec::new(), info: vec!["no SVG mark has this record's key".to_owned()],
            });
        }
    }
    // Censuses: a fact some mark must state, a transfer drawn or folded.
    for c in contract["census"].as_array().into_iter().flatten() {
        let rule = c["rule"].as_str().unwrap_or("").to_owned();
        let var = c["var"].as_str().unwrap_or("").to_owned();
        let lines: Vec<usize> = c["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_u64().map(|l| l as usize)).collect();
        let line = lines.first().copied().unwrap_or(0);
        let target = |m: &&SvgMark| c["target"].as_array().is_none_or(|t| {
            t[0].as_str() == Some(m.elem.as_str()) && match t[1].as_u64() {
                Some(hash) => m.hash == hash.to_string(), None => m.hash.is_empty(),
            } && t.get(2).and_then(|d| d.as_str()).is_none_or(|detail| m.detail == detail)
        });
        if rule == "CENSUS.TRANSFER" || rule == "CENSUS.RESULT" {
            let status = c["status"].as_str().unwrap_or("").to_owned();
            let (from, to) = (c["from"].as_str().unwrap_or(""), c["to"].as_str().unwrap_or(""));
            let kind = if rule == "CENSUS.RESULT" { "census:result" } else { "census:transfer" }.to_owned();
            let fn_line = c["fn_line"].as_u64().unwrap_or(0);
            // (A borrow passed to a call is drawn as the call's icon on the
            // lender's column.)
            // (The census names a place by its variable; a field's arrow
            // starts on the field's column.)
            let root = |v: &str| v.split(['.', '[']).next().unwrap_or(v).to_owned();
            let drawn = status.ends_with(" drawn") && marks.iter().any(|m| m.line == line && match m.elem.as_str() {
                "arrow" => root(&m.var) == from || m.var.rsplit("::").next() == from.rsplit("::").next() || root(&m.to) == to || to == "<caller>" && m.to == "caller",
                "call" => root(&m.var) == from,
                _ => false,
            });
            // A folded transfer (D13, G4): one of its targets' dots on this
            // row, with the arrows at it and the stroke it starts, states it.
            // A target the renderer attached to an exact mark (kind, column
            // hash, event detail) is that mark alone, in one clause.
            type Target<'c> = (String, usize, Vec<(String, String, String, Vec<String>)>, Option<&'c Vec<serde_json::Value>>, &'c serde_json::Value, Option<String>);
            let targets: Vec<Target> = c["targets"].as_array().into_iter().flatten()
                .map(|t| (t["var"].as_str().unwrap_or("").to_owned(), t["line"].as_u64().map_or(line, |l| l as usize),
                    t["facts"].as_array().into_iter().flatten().map(req_of).collect(), t["mark"].as_array(), &t["home"], t["stmt"].as_str().map(str::to_owned))).collect();
            let in_body = |m: &&SvgMark| records.iter().any(|r| r["fn_line"].as_u64() == Some(fn_line) && r["var"].as_str() == Some(m.var.as_str())
                && r["line"].as_u64() == Some(m.line as u64));
            let mut stated_by = None;
            for (target, at, facts, mark, home, stmt) in &targets {
                // (S5e: a transport's or a call result's statement, by its
                // tag, wherever the final SVG put it.)
                if let Some(stmt) = stmt {
                    if let Some(text) = tagged_text(std::slice::from_ref(stmt)) {
                        if facts.iter().all(|(_, _, fact, args)| states(fact, args, &text)) { stated_by = Some(format!("stated by its tagged statement {stmt}")); }
                    }
                    continue;
                }
                // (D46: a statement stated away from its own mark, where it went.)
                if let Some(text) = home_text(home) {
                    if facts.iter().all(|(_, _, fact, args)| states(fact, args, &text)) { stated_by = Some(format!("stated by its home {}@L{at}", home["elem"].as_str().unwrap_or(""))); }
                    continue;
                }
                if let Some(t) = mark {
                    let carrying = |m: &&SvgMark| t[0].as_str() == Some(m.elem.as_str()) && match t[1].as_u64() {
                        Some(hash) => m.hash == hash.to_string(), None => m.hash.is_empty(),
                    } && t.get(2).and_then(|d| d.as_str()).is_none_or(|detail| m.detail == detail);
                    for m in marks.iter().filter(|m| m.line == *at && m.var == *target).filter(carrying).filter(in_body) {
                        if facts.iter().all(|(_, _, fact, args)| states(fact, args, &m.text)) { stated_by = Some(format!("stated by {}@L{}", m.var, m.line)); }
                    }
                    continue;
                }
                // (The target place's own dot; its variable's where the place has none.)
                // (tr3, D22: a `?`'s success value is stated on the `?`'s own note.)
                let marked = |m: &&SvgMark| m.elem == "dot" || m.elem == "note" && target.starts_with("the `?`");
                let exact = marks.iter().any(|m| marked(&m) && m.line == *at && m.var == *target);
                for m in marks.iter().filter(|m| marked(m) && m.line == *at && if exact { m.var == *target } else { root(&m.var) == root(target) }).filter(in_body) {
                    let text = format!("{} || {}", m.text, neighbours(&m.var, m.line, false));
                    if facts.iter().all(|(_, _, fact, args)| states(fact, args, &text)) { stated_by = Some(format!("stated by {}@L{}", m.var, m.line)); }
                }
            }
            // D53: or the marks that stand for its effect (`data-rv-effect`),
            // wherever the drawing put them in its body: one states a
            // target's facts.
            if stated_by.is_none() {
                if let Some(token) = c["token"].as_str() {
                    'carriers: for m in marks.iter().filter(|m| m.effects.iter().any(|e| e == token)).filter(in_body) {
                        let text = format!("{} || {}", m.text, neighbours(&m.var, m.line, false));
                        for (_, _, facts, _, _, _) in &targets {
                            if facts.iter().all(|(_, _, fact, args)| states(fact, args, &text)) {
                                stated_by = Some(format!("stated by its effect's mark {}@L{}", m.var, m.line));
                                break 'carriers;
                            }
                        }
                    }
                }
            }
            // tr2, S5: a transfer typed by effect identity and role: each
            // role its census item lists (`roles`) is named by a line of the
            // final SVG whose `data-rv-stmt` segment carries the effect's tag
            // (`stmt`, the body's def index and the token; a loan's end also as its holder's
            // end, `HoldEnd`), with that name in the line's text, or, on a
            // dot, the dot's own column ("This borrow ends here" on m's dot
            // is m's); or by the effect's own drawn arrow.
            let roles: Vec<&serde_json::Value> = c["roles"].as_array().map(|v| v.iter().collect()).unwrap_or_default();
            let mut missing_roles: Vec<String> = Vec::new();
            // (txp2: the tagged lines' text, kept for a convention's reading
            // where a role is unnamed.)
            let mut tagged_lines: Vec<String> = Vec::new();
            if !roles.is_empty() {
                let tagged = stmt_tags(c);
                let lines: Vec<&StmtLine> = stmt_lines.iter().filter(|l| l.tokens.iter().any(|t| tagged.contains(t))).collect();
                tagged_lines = lines.iter().map(|l| format!("{}@L{}: {}", if l.label.is_empty() { &l.var } else { &l.label }, l.line, l.text)).collect();
                let mut by: Vec<String> = Vec::new();
                for r in &roles {
                    let role_name = r["role"].as_str().unwrap_or("");
                    let names_of: Vec<&str> = r["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
                    let verified = r["stated"].as_array().into_iter().flatten().find_map(|st| {
                        let (elem, var, at, name) = (st[0].as_str()?, st[1].as_str()?, st[2].as_u64()? as usize, st[3].as_str()?);
                        (elem == "arrow" && drawn).then(|| format!("{role_name} named by {elem} {var}@L{at} ({name})"))
                    }).or_else(|| lines.iter().find_map(|l| names_of.iter().find(|n|
                        names_role(&l.text, n) || l.elem == "dot" && (l.var == **n || l.label == **n))
                        .map(|n| format!("{role_name} named by {} {}@L{} ({n})", l.elem, if l.label.is_empty() { &l.var } else { &l.label }, l.line))))
                        // (txp2, `effect_call_mark`: or the call icon that stands
                        // for this effect itself, its `data-rv-effect`: the
                        // argument's own icon, "m is passed to push by mutable
                        // reference …; push's signature lets it store this
                        // reference in muts", names where the borrow goes. A
                        // call icon carries no `data-rv-stmt` of its own.)
                        .or_else(|| marks.iter().filter(|m| m.elem == "call" && in_body(m)
                            && m.effects.iter().any(|e| tagged.iter().any(|t| t.split_once('#').is_some_and(|(_, rest)| rest == e))))
                            .find_map(|m| names_of.iter().find(|n| names_role(&m.text, n))
                                .map(|n| format!("{role_name} named by call {}@L{} ({n}, effect_call_mark)", m.var, m.line))));
                    match verified {
                        Some(v) => by.push(v),
                        None => missing_roles.push(format!("{role_name} ({})", r["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect::<Vec<_>>().join(" | "))),
                    }
                }
                if missing_roles.is_empty() { stated_by = Some(format!("stated by effect and role: {}", by.join("; "))); }
            }
            // (A transport fold names its carrying mark; one with no target
            // can't be verified.)
            let exempt = roles.is_empty() && targets.is_empty() && !status.ends_with(" drawn") && !status.contains(" not_drawn") && !status.ends_with(" no_model_arrow")
                && !status.ends_with(" folded:transport");
            // D43: a call's result passed straight into another call has no
            // arrow; the receiving call's logo or icon on the row states it
            // ("The value returned by s.trim is passed to len").
            let callee = |c: &str| c.trim_end_matches("()").rsplit("::").next().unwrap_or(c).to_owned();
            // (D19: an operator's result is named by its expression, "the
            // result of s + "!"", not as returned by a call; D21: a macro
            // creates its value, "the value created by vec!".)
            // (S5e: read on the result's own tagged statement, which may say
            // "The value f() returns is passed to g".)
            let d43 = |t: &str| (t.contains("returned by") || t.contains("result of") || t.contains(" returns is passed to") || from.ends_with('!') && t.contains("created by"))
                && names(t, &callee(from)) && names(t, &callee(to));
            if stated_by.is_none() && status.ends_with("not_drawn:call_to_call") {
                stated_by = call_marks.iter().find(|(l, t)| *l == line && d43(t))
                    .map(|_| format!("stated by the call {to}@L{line} (D43)"));
            }
            // (D46: with no receiving call's mark on its row, where it went:
            // its own statement, by its tag.)
            if stated_by.is_none() && status.ends_with("not_drawn:call_to_call") {
                stated_by = tagged_text(&tags_of(&c["stmts"])).filter(|t| d43(t)).map(|_| format!("stated by its tagged statement@L{line} (D46)"));
            }
            // (D53: an unstated transfer of a listed limitation is reported
            // as that limitation, not as a missing statement.)
            let limitation = limitation_of(c).filter(|_| !drawn && stated_by.is_none());
            // (D58.4: left out as implied by the caller's mark for the call,
            // `omitted:implied_by <mark>`: that mark must be drawn.)
            let omitted = c["disposition"].as_str().filter(|d| d.starts_with("omitted:implied_by")).filter(|_| home_text(&c["home"]).is_some() && declared(c, true));
            // (A role-typed item's drawn arrow states it only through its
            // roles: an arrow to `*el` doesn't name refs, which keeps it.)
            let ok = (drawn && roles.is_empty()) || exempt || stated_by.is_some() || limitation.is_some() || omitted.is_some();
            let req = (rule.clone(), kind.clone(), "transfer".to_owned(), vec![from.to_owned(), to.to_owned(), status.clone()]);
            let mut info: Vec<String> = if status.ends_with(" dest_unnamed") { vec!["destination not in the model: its kind is owed".to_owned()] }
                else { c["why"].as_str().map(|w| vec![format!("why: {w}")]).unwrap_or_default() };
            let omitted = omitted.filter(|_| stated_by.is_none());
            info.extend(stated_by);
            info.extend(limitation.as_ref().map(|l| format!("limitation:{l}")));
            info.extend(omitted.map(str::to_owned));
            if !ok && !missing_roles.is_empty() {
                info.push(format!("unnamed roles: {}", missing_roles.join(", ")));
                if !tagged_lines.is_empty() { info.push(format!("tagged lines: {}", tagged_lines.join(" | "))); }
            }
            if !ok && !targets.is_empty() {
                info.push(format!("targets: {}", targets.iter().map(|(v, l, ..)| format!("{v}@L{l}")).collect::<Vec<_>>().join(", ")));
            }
            // CR14 (O23): a fold into a mark is accepted only where the
            // destination's own dot is on the row the fold states it on
            // (`fold_dest`); the plugin already marks one whose destination
            // has no boundary there `unresolved:fold_target`. Counted apart
            // from the statement check, as `census:fold_target`.
            if let Some(dest) = c["fold_dest"].as_array() {
                let (dvar, dline) = (dest.first().and_then(|v| v.as_str()).unwrap_or(""), dest.get(1).and_then(|v| v.as_u64()).unwrap_or(0) as usize);
                let on_row = marks.iter().any(|m| m.elem == "dot" && m.line == dline && root(&m.var) == root(dvar));
                let flagged = c["disposition"].as_str().is_some_and(|d| d.starts_with("unresolved:fold_target"));
                // (Its own rule, CENSUS.FOLD, so the per-rule tallies count it
                // apart from the item's CENSUS.TRANSFER / CENSUS.RESULT.)
                let q = ("CENSUS.FOLD".to_owned(), "census:fold_target".to_owned(), "fold_target".to_owned(), vec![from.to_owned(), dvar.to_owned(), status.clone()]);
                out.push(Judged {
                    fixture: fixture.to_owned(), elem: "census".to_owned(), var: var.clone(), line: dline, line_end: None, kinds: vec!["census:fold_target".to_owned()],
                    text: status.clone(), required: vec![q.clone()], missing: if on_row && !flagged { Vec::new() } else { vec![q] },
                    forbidden: Vec::new(), info: vec![format!("fold destination {dvar}@L{dline}{}", if on_row { "" } else { ": no dot there" })],
                });
            }
            out.push(Judged {
                fixture: fixture.to_owned(), elem: "census".to_owned(), var, line, line_end: None, kinds: vec![kind],
                text: status.clone(), required: vec![req.clone()], missing: if ok { Vec::new() } else { vec![req] },
                forbidden: Vec::new(), info,
            });
            continue;
        }
        // (D41: an unwind-only drop with unwind notes off is optional,
        // `optional:unwind_note_off`; nothing is required of it. Nor of a
        // drop in code that never runs, past a call that never returns,
        // D46.2's `exempt:not_runtime`.)
        let optional = c["disposition"].as_str().is_some_and(|d| d.starts_with("optional:") || d == "exempt:not_runtime");
        if rule == "CENSUS.DROP" && (c["required"]["fact"] == "drop_outcome" || c["disposition"] == "proven_no_op" || optional) {
            let no_op = c["disposition"] == "proven_no_op" || optional;
            let q = req_of(&c["required"]);
            // (S5: the statements of the final SVG tagged with the drop's
            // effect, wherever the drawing put them: a dot, a stroke across
            // the row, a call's logo, a header. No renderer record says where.)
            // (S5e: and a drop only exits run, by its exits' occurrences, `stmts`.)
            let mut tagged = stmt_tags(c);
            tagged.extend(tags_of(&c["stmts"]));
            let texts: Vec<&str> = stmt_lines.iter().filter(|l| l.tokens.iter().any(|t| tagged.contains(t))).map(|l| l.text.as_str()).collect();
            let text = texts.join(" || ");
            let stated = no_op || states(&q.2, &q.3, &text);
            // (D46.4: a drop whose statement has no home is listed as that
            // limitation, `no_home`, not as a missing statement.)
            let limitation = limitation_of(c).filter(|_| !stated).map(|l| format!("limitation:{l}"));
            out.push(Judged {
                fixture: fixture.to_owned(), elem: "census".to_owned(), var, line, line_end: None,
                kinds: vec!["census:drop".to_owned()], text,
                required: if no_op { Vec::new() } else { vec![q.clone()] },
                missing: if stated || limitation.is_some() { Vec::new() } else { vec![q] }, forbidden: Vec::new(),
                info: [c["disposition"].as_str(), c["why"].as_str()].into_iter().flatten().map(str::to_owned).chain(limitation).collect(),
            });
            continue;
        }
        let q = req_of(&c["required"]);
        // (D46.2: a store in code that never runs, `exempt:not_runtime`, is
        // no runtime transfer and requires nothing, as the transfer census's.)
        // (D58.4: likewise a loop that draws nothing, `exempt:draws_nothing`:
        // no pass of it shows anything to qualify. vfix8: and a loop whose
        // body lies wholly in code that never runs, `exempt:never_runs`.)
        if matches!(rule.as_str(), "CENSUS.STORE" | "NOTE.LOOP") && c["disposition"].as_str().is_some_and(|d| d.starts_with("exempt:")) {
            out.push(Judged {
                fixture: fixture.to_owned(), elem: "census".to_owned(), var, line, line_end: lines.last().copied().filter(|&l| l != line),
                kinds: vec![q.1.clone()], text: String::new(), required: Vec::new(), missing: Vec::new(), forbidden: Vec::new(),
                info: c["disposition"].as_str().map(str::to_owned).into_iter().collect(),
            });
            continue;
        }
        // (D58.4: a store left out as implied by the caller's mark for the
        // call, `omitted:implied_by <mark>`: that mark must be drawn.)
        if rule == "CENSUS.STORE" && c["disposition"].as_str().is_some_and(|d| d.starts_with("omitted:implied_by")) {
            let by = home_text(&c["home"]).filter(|_| declared(c, true));
            out.push(Judged {
                fixture: fixture.to_owned(), elem: "census".to_owned(), var, line, line_end: None,
                kinds: vec![q.1.clone()], text: by.clone().unwrap_or_default(), required: vec![q.clone()],
                missing: if by.is_some() { Vec::new() } else { vec![q] }, forbidden: Vec::new(),
                info: c["disposition"].as_str().map(str::to_owned).into_iter().collect(),
            });
            continue;
        }
        let fn_line = c["fn_line"].as_u64().unwrap_or(0);
        // Candidates: the place's marks on those lines (any mark there, for
        // a temporary or a note), in this body.
        let in_body = |m: &&SvgMark| records.iter().any(|r| r["fn_line"].as_u64() == Some(fn_line) && r["var"].as_str() == Some(m.var.as_str())
            && r["line"].as_u64() == Some(m.line as u64));
        // (S5e: a transport, CENSUS.STORE, by its tagged statement alone,
        // wherever the final SVG put it.)
        let tags = tags_of(&c["stmts"]);
        let cands: Vec<&SvgMark> = if rule == "CENSUS.STORE" && !tags.is_empty() { Vec::new() } else {
            marks.iter().filter(target).filter(|m| (var.is_empty() || m.var == var) && in_body(m)
                && lines.iter().any(|&l| l >= m.line && l <= m.line_end.unwrap_or(m.line))).collect() };
        let text = cands.iter().map(|m| m.text.as_str()).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>().join(" || ");
        // (D46: and where a statement with no mark of its own on those lines
        // went, a note's included: by its tag.)
        let text = match tagged_text(&tags) { Some(home) => format!("{text} || {home}"), None => text };
        let stated = states(&q.2, &q.3, &text);
        // (D46.4: a statement with no home, the `no_home` limitation.)
        let limitation = limitation_of(c).filter(|_| !stated).map(|l| format!("limitation:{l}"));
        out.push(Judged {
            fixture: fixture.to_owned(), elem: "census".to_owned(), var, line, line_end: lines.last().copied().filter(|&l| l != line),
            kinds: vec![q.1.clone()], text, required: vec![q.clone()], missing: if stated || limitation.is_some() { Vec::new() } else { vec![q] },
            forbidden: Vec::new(), info: limitation.into_iter().collect(),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Tallies.
// ---------------------------------------------------------------------------

#[derive(Default, Clone, Copy)]
pub struct KindRow {
    pub marks: usize,
    pub gap_marks: usize,
    pub required: usize,
    pub missing: usize,
    pub forbidden: usize,
}

#[derive(Default)]
pub struct Tally {
    /// (book?, kind) -> row
    pub kinds: BTreeMap<(bool, String), KindRow>,
    /// (book?, rule) -> (required, missing, forbidden)
    pub rules: BTreeMap<(bool, String), (usize, usize, usize)>,
    /// (fixture, rule) -> (missing, forbidden), for the baseline.
    pub per_fixture: BTreeMap<(String, String), (usize, usize)>,
    /// fixture -> (drawn marks that carry required facts, those facts),
    /// so a coverage gain can't come from a mark disappearing.
    pub carrying: BTreeMap<String, (usize, usize)>,
    /// D53: the transfer census by class (`move`, `copy`, `store`,
    /// `borrow`, `end`, `param`) and outcome (`drawn`, `stated`,
    /// `exempt:<why>`, `unstated`).
    pub transfer_classes: BTreeMap<(String, String), usize>,
    /// S5e: the structured reading of event requirements, by rule and
    /// outcome (`structured:<rule>:<outcome>` in a mark's info).
    pub structured: BTreeMap<String, usize>,
}

impl Tally {
    pub fn add(&mut self, j: &Judged) {
        let book = j.fixture.starts_with("book/");
        for k in &j.kinds {
            let row = self.kinds.entry((book, k.clone())).or_default();
            row.marks += 1;
            let req: Vec<_> = j.required.iter().filter(|r| r.1 == *k).collect();
            let miss = j.missing.iter().filter(|r| r.1 == *k).count();
            row.required += req.len();
            row.missing += miss;
            row.forbidden += j.forbidden.iter().filter(|r| r.1 == *k).count();
            if miss > 0 { row.gap_marks += 1; }
        }
        for r in &j.required {
            let e = self.rules.entry((book, r.0.clone())).or_default();
            e.0 += 1;
        }
        for i in j.info.iter().filter_map(|i| i.strip_prefix("structured:")) { *self.structured.entry(i.to_owned()).or_default() += 1; }
        if j.elem == "census" && j.kinds.iter().any(|k| k == "census:transfer") {
            let (class, status) = j.text.split_once(' ').unwrap_or((j.text.as_str(), ""));
            let outcome = if !j.missing.is_empty() { "unstated".to_owned() }
                else if status == "drawn" { "drawn".to_owned() }
                else if j.info.iter().any(|i| i.starts_with("stated by")) { "stated".to_owned() }
                else if let Some(l) = j.info.iter().find(|i| i.starts_with("limitation:")) { l.clone() }
                else if j.info.iter().any(|i| i.starts_with("omitted:implied_by")) { "omitted:implied_by".to_owned() }
                else { status.to_owned() };
            *self.transfer_classes.entry((class.to_owned(), outcome)).or_default() += 1;
        }
        if j.elem != "census" && !j.required.is_empty() {
            let e = self.carrying.entry(j.fixture.clone()).or_default();
            e.0 += 1;
            e.1 += j.required.len();
        }
        for r in &j.missing {
            self.rules.entry((book, r.0.clone())).or_default().1 += 1;
            self.per_fixture.entry((j.fixture.clone(), r.0.clone())).or_default().0 += 1;
        }
        for r in &j.forbidden {
            self.rules.entry((book, r.0.clone())).or_default().2 += 1;
            self.per_fixture.entry((j.fixture.clone(), r.0.clone())).or_default().1 += 1;
        }
    }

    /// The summary table: per mark kind, non-Book and Book.
    pub fn table(&self) -> String {
        let mut s = String::new();
        for book in [false, true] {
            s.push_str(if book { "\nBook figures\n" } else { "Non-Book figures\n" });
            s.push_str(&format!("{:<22} {:>7} {:>9} {:>7} {:>9} {:>8} {:>9}\n", "kind", "marks", "gap marks", "rate", "required", "missing", "forbidden"));
            let mut total = KindRow::default();
            for ((b, k), r) in &self.kinds {
                if *b != book { continue; }
                let rate = if r.marks > 0 { 100.0 * r.gap_marks as f64 / r.marks as f64 } else { 0.0 };
                s.push_str(&format!("{:<22} {:>7} {:>9} {:>6.1}% {:>9} {:>8} {:>9}\n", k, r.marks, r.gap_marks, rate, r.required, r.missing, r.forbidden));
                if !k.starts_with("census") && !k.starts_with("note") && k != "unmatched" {
                    total.marks += r.marks; total.gap_marks += r.gap_marks; total.required += r.required; total.missing += r.missing; total.forbidden += r.forbidden;
                }
            }
            let rate = if total.marks > 0 { 100.0 * total.gap_marks as f64 / total.marks as f64 } else { 0.0 };
            s.push_str(&format!("{:<22} {:>7} {:>9} {:>6.1}% {:>9} {:>8} {:>9}\n", "(mark kinds)", total.marks, total.gap_marks, rate, total.required, total.missing, total.forbidden));
        }
        s.push_str("\nPer rule (non-Book required/missing/forbidden; Book required/missing/forbidden)\n");
        let rules: BTreeSet<&String> = self.rules.keys().map(|(_, r)| r).collect();
        for r in rules {
            let a = self.rules.get(&(false, r.clone())).copied().unwrap_or_default();
            let b = self.rules.get(&(true, r.clone())).copied().unwrap_or_default();
            s.push_str(&format!("{:<18} {:>7} {:>7} {:>6}   {:>5} {:>5} {:>4}\n", r, a.0, a.1, a.2, b.0, b.1, b.2));
        }
        s.push_str("\nTransfer census by class (D53): outcome count\n");
        let classes: BTreeSet<&String> = self.transfer_classes.keys().map(|(c, _)| c).collect();
        for class in classes {
            let row: Vec<String> = self.transfer_classes.iter().filter(|((c, _), _)| c == class).map(|((_, o), n)| format!("{o} {n}")).collect();
            s.push_str(&format!("{class:<8} {}\n", row.join(", ")));
        }
        let carrying = self.carrying.values().fold((0, 0), |(m, r), c| (m + c.0, r + c.1));
        s.push_str(&format!("\ncontract-carrying: marks {} required {}\n", carrying.0, carrying.1));
        s.push_str(&format!("\nstructured reading (S5e, measured only): {:?}\n", self.structured));
        s.push_str(&format!("\n{}\n", self.summary_line()));
        s
    }

    /// One line for the dashboard: missing required facts and forbidden
    /// claims over every rule (censuses and notes too), all figures, then
    /// the Book's share. `scripts/contract-coverage.py` prints the same.
    pub fn summary_line(&self) -> String {
        let sum = |book: Option<bool>| self.rules.iter().filter(|((b, _), _)| book.is_none_or(|x| x == *b))
            .fold((0, 0), |(m, f), (_, r)| (m + r.1, f + r.2));
        let (all, book) = (sum(None), sum(Some(true)));
        format!("contract-summary: missing {} forbidden {} book-missing {} book-forbidden {}", all.0, all.1, book.0, book.1)
    }
}

/// A `Judged` as one JSON line of the report (`scripts/contract-coverage.py`).
pub fn json_line(j: &Judged) -> String {
    let reqs = |v: &[(String, String, String, Vec<String>)]| v.iter().map(|(r, k, f, a)| serde_json::json!([r, k, f, a])).collect::<Vec<_>>();
    serde_json::json!({
        "fixture": j.fixture, "elem": j.elem, "var": j.var, "line": j.line, "line_end": j.line_end, "kinds": j.kinds,
        "text": j.text, "required": reqs(&j.required), "missing": reqs(&j.missing),
        "forbidden": j.forbidden.iter().map(|(r, k, f, e)| serde_json::json!([r, k, f, e])).collect::<Vec<_>>(), "info": j.info,
    }).to_string()
}

/// S5: the role census reads whole names on the final SVG's tagged lines,
/// a dot's entry per `<br>` line, a lead-in read with each bullet.
#[test]
fn s5_role_names_and_tagged_lines() {
    assert!(names_role("h's resource is no longer mutably borrowed", "h"));
    assert!(!names_role("h's resource is no longer mutably borrowed", "s"));
    assert!(!names_role("The value returned by k.r.len is returned", "len"));
    assert!(names_role("This borrow ends when `inspect` returns", "inspect"));
    // (Two clauses merged into one line keep their own segments; a segment
    // whose text the tooltip doesn't show states nothing.)
    let svg = r#"<svg><circle data-rv-kind="dot" data-rv-var="m" data-rv-line="3" data-tooltip-text="On the If path:&lt;br&gt;• m's borrow of s ends. M is moved" data-rv-stmt="4#BorrowEnd@bb1[0]/loan0;On%20the%20If%20path;m's%20borrow%20of%20s%20ends 4#Move@bb1[1]/_2,4#param:(parameter%201);;m%20is%20moved 4#Drop@bb2[0]/_1;;m%20is%20dropped"/></svg>"#;
    let (lines, absent) = svg_statements_checked(svg);
    assert_eq!((lines.len(), absent), (2, 1), "{lines:#?}");
    assert_eq!(lines[0].text, "On the If path: m's borrow of s ends");
    assert_eq!(lines[0].tokens, ["4#BorrowEnd@bb1[0]/loan0"]);
    assert_eq!(lines[1].tokens, ["4#Move@bb1[1]/_2", "4#param:(parameter 1)"]);
}

#[test]
fn mixed_join_never_assigned_is_scoped_to_its_paths() {
    let args = vec!["x".to_owned()];
    assert!(claims("never_assigned", &args, "x was never assigned a value").is_some());
    assert!(claims("never_assigned", &args,
        "Some paths the borrow checker considers never assigned it. Other paths moved x.").is_none());
    assert!(claims("never_assigned", &args,
        "Some paths moved x. x was never assigned a value.").is_some());
    // (mf7: a later write that may not run is no claim about the past.)
    assert!(claims("never_assigned", &args,
        "If x still holds a value, it is dropped when x is assigned again (or, if x is never assigned again, when x goes out of scope).").is_none());
    assert!(claims("never_assigned", &args, "x was never assigned again").is_none());
}

#[test]
fn d58_1_another_rows_statement_is_no_later_row_claim() {
    let last = vec!["6".to_owned()];
    // (basic_if3's x@L6 carries L10's note, said to be L10's.)
    let homed = "• x's resource is moved to take_ownership. | • At L10: the code on L10 never runs: the condition at L4 is always `true`. The borrow checker still checks it as if it could run.";
    assert!(claims("later_row", &last, homed).is_none());
    // (Control: the same words as the mark's own still claim L10.)
    assert!(claims("later_row", &last, "• x's resource is moved to take_ownership. | • The code on L10 never runs.").is_some());
    assert!(claims("later_row", &last, "At L10: the code never runs. | x is moved at L12").is_some());
    // (txfix14: a path named by its later `?` exit is no claim about L14.)
    assert!(claims("later_row", &last, "• On the early-return `?` at L14 path: This is the last use of this reference in r on this path.").is_none());
}

#[test]
fn loan_end_subject_is_the_whole_place() {
    let args = vec!["r".to_owned()];
    let field = "h.r's shared borrow of the data behind r ends";
    assert!(claims("borrow_ends", &args, field).is_none());
    assert!(claims("borrow_ends", &args, "*r's shared borrow ends").is_none());
    assert!(claims("borrow_ends", &["h.r".to_owned()], field).is_some());
    assert!(claims("borrow_ends", &args, "r's shared borrow ends").is_some());
    assert!(claims("borrow_ends", &args, &format!("{field}; r's shared borrow ends")).is_some());
}

#[test]
fn s1_forbidden_families_read_present_claims_only() {
    let s = vec!["s".to_owned()];
    // A scope end said to happen later is no claim that it happens here.
    assert!(claims("out_of_scope", &s, "If the loop assigned it, its resource is dropped when s goes out of scope.").is_none());
    assert!(claims("out_of_scope", &s, "s goes out of scope. Its resource is dropped.").is_some());
    // D5: the drop flag as "nothing above moved it" alone is false where an
    // assignment can set it again; naming that assignment is the true rule.
    assert!(claims("nothing_above", &[], "It's dropped here only if no branch above moved it.").is_some());
    assert!(claims("nothing_above", &[], "If the loop assigned it or no branch above moved it, its resource is dropped when s goes out of scope.").is_none());
    // A store into a part names the part as the subject.
    let grid = vec!["grid".to_owned()];
    assert!(claims("reassign_self", &grid, "An element of grid is assigned a new value; the rest of grid is unchanged").is_none());
    assert!(claims("reassign_self", &grid, "grid is assigned a new value").is_some());
}


#[test]
fn mixed_loan_end_claims_require_the_exact_qualifier() {
    let path = vec!["r".to_owned(), "On the Else path: ".to_owned()];
    assert!(claims("borrow_ends", &path, "r's immutable borrow ends").is_some());
    assert!(claims("borrow_ends", &path, "On the If path: r's immutable borrow ends").is_some());
    assert!(claims("borrow_ends", &path, "On the Else path: r's immutable borrow ends").is_none());
    assert!(claims("borrow_ends", &path,
        "On the Else path: r stops using its reference | r's immutable borrow ends").is_some());
    let loan = vec!["r".to_owned(), "loan:a".to_owned()];
    assert!(claims("borrow_ends", &loan, "r's immutable borrow ends; this is the borrow of a").is_none());
    assert!(claims("borrow_ends", &loan, "r's immutable borrow ends; this is the borrow of another").is_some());
    assert!(claims("borrow_ends", &loan, "r's immutable borrow ends; the borrow checker tracks a borrow of a here").is_none());
    assert!(claims("borrow_ends", &loan, "r's immutable borrow ends; the borrow checker tracks a borrow of another here").is_some());
    let deref = vec!["r".to_owned(), "loan:the data behind v".to_owned()];
    assert!(claims("borrow_ends", &deref, "r's immutable borrow ends; this is the borrow of the data behind v").is_none());
    // (intU10: D20's sentence period.)
    assert!(claims("borrow_ends", &deref, "r's immutable borrow ends; this is the borrow of the data behind v.").is_none());
    assert!(claims("borrow_ends", &deref, "r's immutable borrow ends; this is the borrow of v").is_some());
}

#[test]
fn w2_separate_binding_does_not_excuse_false_write_claims() {
    let binding = vec!["r".to_owned(), "binding".to_owned()];
    assert!(claims("write_misread", &binding,
        "r mutably borrows a value | *r is assigned a new value through r").is_none());
    assert!(claims("write_misread", &["r".to_owned()], "r mutably borrows a value").is_some());
    for false_clause in ["r is borrowed here", "r is given a copy", "(moved from x)"] {
        assert!(claims("write_misread", &binding,
            &format!("r mutably borrows a value | {false_clause}")).is_some());
    }
}

#[test]
fn transfer_fold_requires_one_clause_on_its_selected_mark() {
    let args = vec!["move".to_owned(), "source".to_owned(), "destination".to_owned()];
    assert!(states("transport_clause", &args, "Move from source to destination"));
    assert!(!states("transport_clause", &args, "source is moved | destination holds a value"));
    assert!(!states("transport_clause", &args, "source is moved || destination holds a value"));
    // MF2: a borrowed temporary's contents, in one clause naming both.
    let holds = vec!["holds".to_owned(), "the value moved out of u".to_owned(), "field 0 of a temporary value".to_owned()];
    assert!(states("transport_clause", &holds, "The referent, field 0 of a temporary value, holds the value moved out of u"));
    assert!(!states("transport_clause", &holds, "a is a shared reference to field 0 of a temporary value | u is moved"));
    let svg = r#"<svg><circle data-rv-kind="dot" data-rv-var="source" data-rv-line="3" data-hash="7" data-tooltip-text="Move from source to destination"/></svg>"#;
    let fold = |mark: serde_json::Value| serde_json::json!({"marks": [{"elem": "dot", "var": "source", "line": 3, "fn_line": 1}], "census": [{
        "rule": "CENSUS.TRANSFER", "fn_line": 1, "var": "source", "lines": [3], "from": "source", "to": "destination",
        "status": "move folded:transport",
        "targets": [{"var": "source", "line": 3, "mark": mark,
            "facts": [{"rule": "CENSUS.TRANSFER", "kind": "census:transfer", "fact": "transport_clause", "args": args}]}]
    }]});
    assert!(!check("fixture", svg, &fold(serde_json::json!(["dot", 8, ""]))).last().unwrap().missing.is_empty());
    assert!(check("fixture", svg, &fold(serde_json::json!(["dot", 7, ""]))).last().unwrap().missing.is_empty());
    // Another event on the same column and row cannot carry this fold.
    assert!(!check("fixture", svg, &fold(serde_json::json!(["dot", 7, "move"]))).last().unwrap().missing.is_empty());
    // A transport fold names its carrying mark; without one it is not verified.
    let mut unnamed = fold(serde_json::Value::Null);
    unnamed["census"][0]["targets"] = serde_json::json!([]);
    assert!(!check("fixture", svg, &unnamed).last().unwrap().missing.is_empty());
}

/// cal1o: the phrase families corrected against ver8's hand judgments.
#[test]
fn cal1o_phrase_families_follow_the_judged_records() {
    let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    // C028: "moves" states the moved reason as well as "moved" does.
    let c028 = "x has no value here. The borrow checker considers both skipped assignments and moves, so x can't be used here";
    assert!(states("maybe_why", &a(&["moved"]), c028));
    assert!(!states("maybe_why", &a(&["moved"]), "x was removed from the list"));
    // P002: a value dropped here is not the binding leaving its scope.
    assert!(!states("scope_end", &[], "On this path, b's value is dropped here; any Box allocation it still owns is freed."));
    assert!(states("scope_end", &[], "b goes out of scope. Its resource is dropped."));
    // c6_10: no clause names a constant as borrowed.
    let consts = a(&["\"negative\"", "\"positive\"", "\"zero\""]);
    assert!(claims("constant_loan", &consts,
        "msg holds a shared reference here | The borrow checker keeps \"negative\" and \"positive\" and \"zero\" borrowed while msg is in use").is_some());
    assert!(claims("constant_loan", &consts, "msg holds a shared reference to the string literal \"zero\"").is_none());
    assert!(claims("constant_loan", &a(&["5"]), "r immutably borrows 5").is_some());
    assert!(claims("constant_loan", &a(&["5"]), "r's borrow ends at L5").is_none());
    // S072/S080: an Option has no field `.0`; its methods are source.
    assert_eq!(claims("enum_field", &a(&["o"]), "s's resource is mutably borrowed by o.0; s can't be used").as_deref(), Some("o.0"));
    assert!(claims("enum_field", &a(&["o"]), "the Some payload of o is moved; o.as_ref() borrows it").is_none());
    assert!(claims("enum_field", &a(&["o"]), "Move from po.0 to x").is_none());
    // (intU10: D17's callee as written, a method without its arguments.)
    assert!(claims("enum_field", &a(&["x"]), "b receives the value returned by x.is_some").is_none());
    assert!(claims("enum_field", &a(&["p.o"]), "p.o.0 is moved").is_some());
    // M26: "prevents using" states that the place can't be used.
    assert!(states("usable", &a(&["unusable"]), "s2 is the owner of the resource. An exclusive borrow prevents using s2 here"));
    // M28: a region holder's stated last use is the reason its loans end.
    assert!(states("region_end", &a(&["m2"]), "m2's mutable borrow ends; this is the borrow of u | This is the last use of this reference in m2 on this path."));
    assert!(!states("region_end", &a(&["m2"]), "m2's mutable borrow ends; this is the borrow of u"));
    // S059: `**pp = s4` moves into the referent, not the reference slot.
    assert!(claims("moved_to_slot", &a(&["pp"]), "s4's resource is moved to pp").is_some());
    assert!(claims("moved_to_slot", &a(&["pp"]), "s4's resource is moved to **pp").is_none());
    assert!(claims("moved_to_slot", &a(&["pp"]), "s4's resource is moved to pp.0").is_none());
}

/// fx2: the predicates ver9's hand judgments found wrong (C09/C24, P13, F27,
/// F06/F21, plus the loop-exit and enum-payload words).
#[test]
fn fx2_predicates_follow_the_ver9_judgments() {
    let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    // C09/C24: "doesn't use it again" states that the holder is unused after.
    assert!(states("unused_holder", &a(&["m2"]), "The borrow ended here; its holder m2 doesn't use it again on this path."));
    assert!(states("tuple_whole", &a(&["slots"]), "The borrow ended here; its holder slots.1 doesn't use it again on this path. | The borrow checker keeps this borrow while slots is in use, because it tracks the tuple slots as a whole."));
    assert!(!states("tuple_whole", &a(&["slots"]), "The borrow ended here; its holder slots.1 doesn't use it again on this path."));
    assert!(!states("unused_holder", &a(&["m2"]), "The borrow ended here; its holder m2 reads it later."));
    // P13: the `t` of "can't" is not the name `t`.
    assert!(!names("p.a can't be used until the borrow ends", "t"));
    assert!(!names("it can't be used", "can"));
    assert!(names("t's resource is moved", "t"));
    assert!(names("moved to t, then used", "t"));
    // F27: "A value inside x was moved out" is a part, not x as a whole.
    assert!(claims("whole_move", &a(&["x"]), "A value inside x was moved out earlier.").is_none());
    assert!(claims("whole_move", &a(&["x"]), "x was moved out earlier.").is_some());
    // F06/F21: the continuation clause is what is blamed, not the true end beside it.
    let f06 = "r's immutable borrow ends. | This local loan end does not establish unrestricted access on the continuation: the lifetime carried by r constrains this loan there.";
    let blamed = claims("borrow_ends", &a(&["r"]), f06).unwrap_or_default();
    assert!(blamed.contains("does not establish unrestricted access"), "{blamed}");
    assert!(claims("borrow_ends", &a(&["r"]), "r's immutable borrow ends.").unwrap_or_default().starts_with("r's"));
}

/// cal1o F031: two records with one key (an owner stroke before a partial
/// move, the partly moved diagonal after it, `#2` in the SVG) are each
/// judged on their own elements, not on the pooled text.
#[test]
fn cal1o_same_key_records_pair_by_svg_ordinal() {
    let svg = r##"<svg>
<line data-hash="2" data-rv-id="jl@L1-2:branch_line:full_privilege/side1" data-rv-kind="branch_line" data-rv-state="full_privilege" data-rv-var="jl" data-rv-line="1" data-rv-line-end="2" data-rv-leg="6.0" data-tooltip-text="jl is the owner of the resource"/>
<line data-hash="2" data-rv-id="jl@L1-2:branch_line:full_privilege#2/side1" data-rv-kind="branch_line" data-rv-state="full_privilege" data-rv-var="jl" data-rv-line="1" data-rv-line-end="2" data-rv-leg="6.0" data-tooltip-text="jl is partially moved: jl.a was moved out"/>
</svg>"##;
    let rec = |forbid: bool| serde_json::json!({"elem": "branch_line", "var": "jl", "line": 1, "line_end": 2, "detail": "full_privilege", "leg": "6.0",
        "kinds": ["stroke:own"], "required": [],
        "forbidden": if forbid { serde_json::json!([{"rule": "OWN.F1", "kind": "stroke:own", "fact": "owner_word", "args": ["jl"]}]) } else { serde_json::json!([]) }});
    let judged = check("f", svg, &serde_json::json!({"marks": [rec(false), rec(true)]}));
    assert_eq!(judged.len(), 2);
    assert!(judged.iter().all(|j| j.forbidden.is_empty()), "{judged:#?}");
    // The owner text itself on the partly moved record is still caught.
    let judged = check("f", svg, &serde_json::json!({"marks": [rec(true), rec(false)]}));
    assert!(judged.iter().any(|j| !j.forbidden.is_empty()));
}

/// intJ: the Book check's over-strict demands (mf6's list). A move the
/// census files under the "deref" protocol (`s1 + &s2`: the deref coercion
/// is `&s2`'s, `Deref::deref` takes `&self`) is read as the move it is; a
/// borrow folded into a deref still owes deref words.
#[test]
fn intj_deref_fold_of_a_move_reads_as_the_move() {
    let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(states("protocol_transport", &a(&["s1", "move", "deref"]), "s1's resource is moved into s1 + &s2"));
    assert!(!states("protocol_transport", &a(&["s1", "move", "deref"]), "s1's resource is borrowed by s1 + &s2"));
    assert!(!states("protocol_transport", &a(&["s2", "shared", "deref"]), "s2's resource is immutably borrowed by s1 + &s2"));
    assert!(states("protocol_transport", &a(&["s2", "shared", "deref"]), "s2's resource is immutably borrowed; the reference passed on points to the data s2 dereferences to"));
}

#[test]
fn lfh_places_are_compared_as_places_not_spellings() {
    assert_eq!(place_written("(*y)"), "*y");
    assert_eq!(place_written("(*v)[0]"), "v[0]");
    assert_eq!(place_written("(*self).n"), "self.n");
    assert_eq!(place_written("(*self.r).n"), "self.r.n");
    assert_eq!(place_written("a shared reference to (*(*d))"), "a shared reference to **d");
    assert_eq!(place_written("Copy from c to (*z). The reference"), "Copy from c to *z. The reference");
    assert_eq!(place_written("the result of ``s1 + &s2``"), "the result of s1 + &s2");
    // The same place in either spelling is named.
    assert!(names("`assert_eq!` receives a shared reference to `*y`", "(*y)"));
    assert!(names("A shared reference to `v[0]` is passed to `println!`", "(*v)[0]"));
    assert!(names("Move from the result of `s1 + &s2` to s3", "the result of ``s1 + &s2``"));
    assert!(names("the result of ``s1 + &s2``", "the result of `s1 + &s2`"));
    // Another place is not: `y` is not `*y`, `v` is not `v[0]`.
    assert!(!names("a shared reference to `y`", "(*y)"));
    assert!(!names("a shared reference to `v`", "(*v)[0]"));
    // A forbidden claim about a place is read in either spelling.
    let r = vec!["(*r)".to_owned()];
    assert_eq!(claims("borrow_ends", &r, "*r's shared borrow ends").is_some(), claims("borrow_ends", &r, "(*r)'s shared borrow ends").is_some());
}

// ─── chk1: named conventions ─────────────────────────────────────────

/// chk1 (coordinator decision 12-11): requirements the contract makes that
/// the drawing meets in another true way, or can't meet with a name a
/// student knows. A missing fact (or forbidden claim) one of these explains
/// is counted under its name (`convention:<name>` in the record's info),
/// not as missing. Each was judged on orc0's classes plus five more examples
/// per class (night2/codexfix-cx-rv3-chk1.md).
pub const CONTRACT_CONVENTIONS: &[(&str, &str)] = &[
    ("row_target", "REF.R2: a reference's stroke names the place it refers to on its rows (`o is a shared reference to c`, before `*w = &d` re-points it), not every lender its region could hold: wording follows what runs"),
    ("internal_name", "a holder or lender that is a compiler temporary or a `for` loop's iterator has no name a student knows; the text names the variable that uses the loan"),
    ("release_names_variable", "REL.R2: a lender's release names the variable that held the loan (`r held this borrow`), not the call that made it (`last_mut`)"),
    ("holder_end_names_owner", "REL.H1: a holder's end names the owner whose data the loan is of (`this is the borrow of c`), not the reference it reborrowed through"),
    ("arg_not_a_place", "the requirement's argument isn't a place (`f)`, `(outer`, `(|| String::new())`: a callee's text cut at a parenthesis), so no text can name it"),
    ("reassign_stated_on_trunk_dot", "REASSIGN.R1 on an exit's mark of `s = f()?`: the mark says what happens on the exit path; the new value is stated on the row's other dot, where the assignment runs"),
    ("drop_in_unmodelled_fn", "CENSUS.DROP in a function the drawing doesn't model (`// rustviz: hide`, an async fn's body, #135): no mark exists to state it"),
    ("move_in_source_is_call_result", "MOVEIN.R2: the moved-in value's source is named as the value a call returned (`the Some payload of the value returned by next`), not the call's receiver"),
    ("lender_names_region_user", "OWN.C1: a lender's stroke names the variable that keeps it borrowed (`stays borrowed while q is in use`), not the holder that first took the loan"),
    ("unreachable_brace", "DROP.R2 on a loop body's closing brace that no path reaches: its dot says so, and the drops happen at the exits"),
    ("end_held_by_iterator", "CENSUS.TRANSFER: a borrow end whose only unnamed role is the `for` loop's iterator holding it"),
    ("end_names_reborrowing_variable", "CENSUS.TRANSFER (txp2): a borrow end whose only unnamed role is the call that reborrowed through a reference (`len` of `x4.len()`): its tagged line names that reference's last use, `x4 uses this borrow for the last time here`, as REL.R2's release_names_variable"),
];

/// chk1: forbidden claims judged true, one by one: (fixture, rule, column, why).
pub const CONTRACT_TRUE_TEXT: &[(&str, &str, &str, &str)] = &[
    ("copy_field_assign", "REASSIGN.F1", "b", "`b.f = 1.5` writes a field of the union b, which replaces b's value: `b is assigned a new value` is true"),
    ("rv3_issues/1735_deref_deref_write", "REASSIGN.F1", "b", "`**b = String::new()`: the value at **b is replaced; the text says the Box at *b itself is not"),
    ("or_pattern_join_review", "PART.F1", "t.1", "on the (false, y, (x, _)) path t.1 itself is moved whole to y; the clause is scoped to that path"),
    ("or_pattern_join_review", "PART.F1", "t.2", "on the (true, (x, _), y) path t.2 itself is moved whole to y; the clause is scoped to that path"),
    ("arm_binding_value_1327", "STATIC.F1", "r5", "`r5 can refer to \"d\" or data within s5` names the literal as a possible referent, not as a lender or a loan"),
];

/// The `CONTRACT_CONVENTIONS` rule that explains one missing fact.
fn missing_convention(j: &Judged, m: &(String, String, String, Vec<String>)) -> Option<&'static str> {
    let (rule, fact, args) = (m.0.as_str(), m.2.as_str(), &m.3);
    let says = |w: &[&str]| w.iter().any(|w| j.text.contains(w));
    let internal = args.iter().any(|a| a == "<temporary>" || a == "<iterator>");
    match rule {
        // (A callee's text cut at a parenthesis: unbalanced, or a call
        // standing where a place name should be.)
        "INIT.R2" | "HOLD.R2" | "REL.H1" if args.iter().any(|a| a.matches('(').count() != a.matches(')').count() || a.starts_with("(|")
            || (a.contains('(') && !a.starts_with("(temporary"))) => Some("arg_not_a_place"),
        "HOLD.R2" | "REL.R2" | "REL.H1" if internal => Some("internal_name"),
        "REF.R2" if fact == "names_all" && !args.iter().any(|a| a.starts_with('<')) => {
            // The places the text says it refers to: after "reference to ", up to the sentence's end.
            let named: Vec<&str> = j.text.split("reference to ").skip(1).map(|t| t.split(['.', '|']).next().unwrap_or("")).collect();
            named.iter().any(|t| args.iter().any(|a| t.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '"')).any(|w| w == a)))
                .then_some("row_target")
        }
        "REL.R2" if fact == "name" && says(&["held this borrow", "tracks this loan through ", "includes this loan among the possible sources of ", "isn't used while it holds", "uses this borrow", "end of the borrow"]) => Some("release_names_variable"),
        "REL.H1" if fact == "name" && says(&["this is the borrow of", "the borrow checker tracks a borrow of", "'s immutable borrow of ", "'s mutable borrow of ", "'s shared borrow of "]) => Some("holder_end_names_owner"),
        "REASSIGN.R1" if says(&["goes out of scope here"]) => Some("reassign_stated_on_trunk_dot"),
        "CENSUS.DROP" if j.info.iter().any(|i| i == "owed:no_body_model") => Some("drop_in_unmodelled_fn"),
        "MOVEIN.R2" if says(&["the value returned by"]) => Some("move_in_source_is_call_result"),
        "OWN.C1" if says(&["stays borrowed while"]) => Some("lender_names_region_user"),
        "DROP.R2" if says(&["No path reaches this closing brace"]) => Some("unreachable_brace"),
        "CENSUS.TRANSFER" if j.info.iter().any(|i| i.strip_prefix("unnamed roles: ").is_some_and(|r| r.starts_with("holder (") && !r.contains("), ") && r.contains("iterator")))
            => Some("end_held_by_iterator"),
        // (txp2: only a callee holder, a plain method or function name, and
        // a tagged line naming a variable's last use of the borrow.)
        "CENSUS.TRANSFER" if args.get(2).is_some_and(|s| s.starts_with("end "))
            && j.info.iter().any(|i| i.strip_prefix("unnamed roles: holder (").and_then(|r| r.strip_suffix(')')).is_some_and(|r| !r.contains(['(', ')', '|', ' ', '!'])))
            && j.info.iter().any(|i| i.strip_prefix("tagged lines: ").is_some_and(|t| t.contains(" uses this borrow for the last time here") || t.contains("'s last use at L")))
            => Some("end_names_reborrowing_variable"),
        _ => None,
    }
}

/// chk1: takes the items the conventions explain out of a record's missing
/// and forbidden lists (noting each in its info), and returns their names.
pub fn apply_conventions(j: &mut Judged) -> Vec<&'static str> {
    let mut hit = Vec::new();
    let missing = std::mem::take(&mut j.missing);
    for m in missing {
        match missing_convention(j, &m) {
            Some(name) => { hit.push(name); j.info.push(format!("convention:{name}:{}", m.0)); }
            None => j.missing.push(m),
        }
    }
    let forbidden = std::mem::take(&mut j.forbidden);
    for f in forbidden {
        if CONTRACT_TRUE_TEXT.iter().any(|(fx, rule, var, _)| *fx == j.fixture && *rule == f.0 && *var == j.var) {
            hit.push("true_text");
            j.info.push(format!("convention:true_text:{}", f.0));
        } else {
            j.forbidden.push(f);
        }
    }
    hit
}

#[test]
fn chk1_conventions_take_only_what_they_name() {
    let mut j = Judged { fixture: "x".into(), elem: "stroke".into(), var: "o".into(), line: 3, line_end: None, kinds: vec![],
        text: "o holds an immutable reference. o is a shared reference to c".into(), required: vec![], info: vec![],
        missing: vec![("REF.R2".into(), "stroke:ref".into(), "names_all".into(), vec!["c".into(), "d".into()]),
                      ("REF.R2".into(), "stroke:ref".into(), "names_all".into(), vec!["e".into(), "f".into()])],
        forbidden: vec![] };
    assert_eq!(apply_conventions(&mut j), vec!["row_target"]);
    assert_eq!(j.missing.len(), 1, "a reference to c says nothing about e or f");
}

#[test]
fn txp2_end_names_reborrowing_variable_takes_only_a_callee_holder() {
    let item = |info: Vec<&str>| Judged { fixture: "x".into(), elem: "census".into(), var: "v4".into(), line: 38, line_end: None, kinds: vec![],
        text: "end folded:statement".into(), required: vec![], info: info.into_iter().map(str::to_owned).collect(),
        missing: vec![("CENSUS.TRANSFER".into(), "census:transfer".into(), "transfer".into(), vec!["len".into(), "x4".into(), "end folded:statement".into()])],
        forbidden: vec![] };
    // (The callee `len` unnamed, the reference x4's last use named: accepted.)
    let mut j = item(vec!["unnamed roles: holder (len)", "tagged lines: v4@L38: x4 uses this borrow for the last time here."]);
    assert_eq!(apply_conventions(&mut j), vec!["end_names_reborrowing_variable"]);
    // (No line naming a variable's last use: still missing.)
    let mut j = item(vec!["unnamed roles: holder (len)", "tagged lines: v4@L38: v4's resource is no longer immutably borrowed"]);
    assert!(apply_conventions(&mut j).is_empty());
    // (A lender unnamed too, or a macro holder: still missing.)
    let mut j = item(vec!["unnamed roles: lender (v4), holder (len)", "tagged lines: v4@L38: x4 uses this borrow for the last time here."]);
    assert!(apply_conventions(&mut j).is_empty());
    let mut j = item(vec!["unnamed roles: holder (macro | vec!)", "tagged lines: r@L16: r uses this borrow for the last time here."]);
    assert!(apply_conventions(&mut j).is_empty());
}

#[test]
fn txp2_effect_call_mark_names_a_role() {
    let census = serde_json::json!({"marks": [{"elem": "call", "var": "m", "line": 21, "fn_line": 1}], "census": [{
        "rule": "CENSUS.TRANSFER", "fn_line": 1, "var": "m", "lines": [21], "from": "m", "to": "push", "status": "borrow drawn",
        "stmt": "4#Borrow@bb11[5]/loan10",
        "roles": [{"role": "lender", "names": ["m"]}, {"role": "holder", "names": ["muts"]}]
    }]});
    let svg = |effect: &str, text: &str| format!(r#"<svg><use data-rv-kind="call" data-rv-var="m" data-rv-line="21" data-hash="8" data-rv-effect="{effect}" data-tooltip-text="{text}"/></svg>"#);
    let stores = "m is passed to push by mutable reference. push may read or write it; push's signature lets it store this reference in muts, so m stays borrowed while muts is in use";
    // (The effect's own call icon names where the borrow goes: stated.)
    assert!(check("fixture", &svg("Borrow@bb11[5]/loan10 Borrow@bb11[6]~bb12[0]/op1", stores), &census).last().unwrap().missing.is_empty());
    // (Another effect's icon, or one that doesn't name the keeper: not.)
    assert!(!check("fixture", &svg("Borrow@bb11[3]/loan9", stores), &census).last().unwrap().missing.is_empty());
    assert!(!check("fixture", &svg("Borrow@bb11[5]/loan10", "m is passed to push by mutable reference. push may read or write it"), &census).last().unwrap().missing.is_empty());
}
