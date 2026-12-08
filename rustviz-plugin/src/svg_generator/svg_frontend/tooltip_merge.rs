//! lfE: a single-renderer tooltip states each fact once (D40.2).
//!
//! Applied at the D20 join (`titles::sentences`), so every tooltip of the
//! single renderer goes through it, whichever producer composed it. The
//! producers each state their own effect (a lend, the call it goes to,
//! the holder's end, the path it is on); several of them on one mark
//! restate one fact. This pass reads a tooltip's notes and
//! - names a note's path once, in one form ("On the `If` path: …"; the
//!   suffix "(on the `If` path)" and a doubled hedge "On the `If` path:
//!   Depending on the path, …" are the same label);
//! - drops the notes another note on the same path states in full
//!   (`subsume`): a caller's loan's hold end said three ways, a
//!   formatting macro's borrow said as a lend, a pass and a transfer, a
//!   reference returned said as a return and as a hand-off;
//! - joins a macro's element copies into one note, each element named;
//! - drops a sentence the tooltip already stated on that path or on every
//!   path;
//! - states a note that holds on several paths once, naming the paths
//!   ("On the `If` and `Else` paths: …"), and a note that holds on every
//!   path once, with no label.
//!
//! It reads the producers' own templates (the words they write), never
//! the program: which place, loan or path a note is about is the
//! producer's (MIR) fact, and two notes are merged only when they name
//! the same places. A note it doesn't recognize is left as it is.

use crate::svg_generator::hover_messages::{SPAN_BEGIN, SPAN_END};
use std::collections::{BTreeMap, BTreeSet};

/// A code span's ends in the working text (`mark`).
const O: char = '\u{1}';
const C: char = '\u{2}';
const BULLET: &str = "• ";

fn mark(text: &str) -> String {
    text.replace(SPAN_BEGIN, "\u{1}").replace(SPAN_END, "\u{2}")
}

fn unmark(text: &str) -> String {
    text.replace(O, SPAN_BEGIN).replace(C, SPAN_END)
}

/// The text with its code spans' markers removed: what a student reads,
/// for comparing two labels written with and without code font.
fn plain(text: &str) -> String {
    text.chars().filter(|&c| c != O && c != C).collect()
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => c.to_ascii_uppercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

/// The first word in lower case where it is a plain capitalized word
/// (never a code span or a name such as `RustViz`).
fn lower_first(text: &str) -> String {
    let word = text.split_whitespace().next().unwrap_or("").trim_end_matches([',', ':', ';', '.']);
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() && word.chars().skip(1).all(|c| c.is_ascii_lowercase()) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

fn no_period(text: &str) -> &str {
    text.trim_end().strip_suffix('.').unwrap_or(text.trim_end())
}

/// The first occurrence of `sep` in `text` outside a code span.
fn find_top(text: &str, sep: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, ch) in text.char_indices() {
        match ch {
            O => depth += 1,
            C => depth -= 1,
            _ if depth == 0 && text[i..].starts_with(sep) => return Some(i),
            _ => {}
        }
    }
    None
}

/// `text` split at each `sep` outside a code span.
fn split_top<'t>(text: &'t str, sep: &str) -> Vec<&'t str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = find_top(rest, sep) {
        out.push(&rest[..i]);
        rest = &rest[i + sep.len()..];
    }
    out.push(rest);
    out
}

/// The path a note is qualified by.
#[derive(Clone, Debug, PartialEq)]
enum Label {
    /// An arm's label, "On the `If` path".
    Path(String),
    /// Any other qualifier written before the note, and whether a comma
    /// (not a colon) follows it: "On an outgoing branch, …", "If `a > b`
    /// is true: …".
    Phrase(String, bool),
}

impl Label {
    fn key(&self) -> String {
        match self {
            Label::Path(l) => format!("path:{}", plain(l)),
            // (One `?`'s early return, written two ways: "On the early-return
            // path through the `?` expression at L2:C13", "On the
            // early-return `?` at L2:C13 path".)
            Label::Phrase(p, _) if p.contains("early-return") && p.contains('?') =>
                // (`L2:C13`, or `L2` where the line has one `?`, bkfix 14.)
                format!("early-return:{}", plain(p).split_whitespace()
                    .find(|w| w.strip_prefix('L').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
                    .map_or("", |w| w.trim_end_matches(|c: char| !c.is_ascii_digit()))),
            Label::Phrase(p, _) => format!("phrase:{}", plain(p).to_lowercase()),
        }
    }
}

/// The qualifiers a producer writes before a note with a comma: their
/// starts.
const COMMA_PHRASES: [&str; 6] = ["On an outgoing branch", "If the function returns through ", "On an alternative control-flow path from this row",
    "On an alternative path inside this macro invocation", "On the early-return ", "If this match guard fails"];
/// The qualifiers written with a colon: their starts.
const COLON_PHRASES: [&str; 6] = ["On the exit path from ", "On the path that leaves the loop", "On the path that runs the loop's body",
    "If the pattern matches", "If the pattern doesn't match", "On the path through the "];

#[derive(Clone, Debug)]
struct Note {
    bullet: bool,
    labels: Vec<Label>,
    body: String,
    /// Its one path was written after it, "… (on the `If` path)": so it
    /// stays, unless the note is merged with another path's.
    suffix: bool,
}

impl Note {
    fn key(&self) -> String {
        let mut keys: Vec<String> = self.labels.iter().map(Label::key).collect();
        keys.sort();
        keys.join("|")
    }
    /// Its statement as a note starts, with a capital (D20 writes "a
    /// shared reference to `x`" first in a note as "A shared …").
    fn plain_body(&self) -> String { upper_first(no_period(&self.body)) }
}

/// A short arm label, as the producers write one.
fn is_label(label: &str) -> bool {
    !label.is_empty() && plain(label).len() <= 60 && !label.starts_with("path") && find_top(label, ": ").is_none()
        && find_top(label, ". ").is_none() && find_top(label, ", where").is_none()
}

/// A note's path qualifier and its statement.
fn parse(text: &str) -> (Vec<Label>, String, bool) {
    let mut labels = Vec::new();
    let mut body = text.to_owned();
    let mut suffix = false;
    // (D71.3: an `if` without `else`'s path, "If the condition is false: …",
    // is an arm's path like "On the If path: …", and merges with it.)
    if let Some((label, rest)) = crate::svg_generator::hover_messages::no_else_lead(text) {
        labels.push(Label::Path(label.to_owned()));
        body = rest.to_owned();
    }
    if let (true, Some(rest)) = (labels.is_empty(), text.strip_prefix("On the ")) {
        // ("On the `If` path: …", "On the `If` and `Else` paths: …")
        let one = find_top(rest, " path: ").map(|i| (i, " path: ".len(), false));
        let many = find_top(rest, " paths: ").map(|i| (i, " paths: ".len(), true));
        if let Some((i, len, many)) = [one, many].into_iter().flatten().min_by_key(|(i, ..)| *i) {
            let label = &rest[..i];
            if is_label(label) {
                if many {
                    for part in split_top(label, ", ").into_iter().flat_map(|p| split_top(p, " and ")) {
                        labels.push(Label::Path(part.to_owned()));
                    }
                } else {
                    labels.push(Label::Path(label.to_owned()));
                }
                body = rest[i + len..].to_owned();
            }
        }
    }
    if labels.is_empty() && COMMA_PHRASES.iter().any(|p| text.starts_with(p)) {
        if let Some(i) = find_top(text, ", ") {
            let head = &text[..i];
            if find_top(head, ". ").is_none() && find_top(head, ": ").is_none() {
                labels.push(Label::Phrase(head.to_owned(), true));
                body = upper_first(&text[i + 2..]);
            }
        }
    }
    if labels.is_empty() && (COLON_PHRASES.iter().any(|p| text.starts_with(p)) || text.starts_with("If ")) {
        // ("If `a > b` is true: …", the test of a `&&`'s right side.)
        if let Some(i) = find_top(text, ": ") {
            let head = &text[..i];
            let test = head.ends_with(" is true") || head.ends_with(" is false");
            if (test || !head.starts_with("If ") || COLON_PHRASES.iter().any(|p| head.starts_with(p)))
                && find_top(head, ", ").is_none_or(|_| head.contains(", where")) && find_top(head, ". ").is_none() && plain(head).len() <= 90 {
                labels.push(Label::Phrase(head.to_owned(), false));
                body = text[i + 2..].to_owned();
            }
        }
    }
    // ("… is returned to the caller (on the `If` path)."; D71.3: "… (on
    // the path where the condition is false).")
    if labels.is_empty() {
        use crate::svg_generator::data::{no_else_case, NO_ELSE_ARM, NO_ELSE_LET_ARM};
        let trimmed = no_period(&body).to_owned();
        if let Some((label, head)) = [NO_ELSE_ARM, NO_ELSE_LET_ARM].into_iter().find_map(|label|
            Some((label, trimmed.strip_suffix(&format!(" (on the path where {})", no_else_case(label)?))?.to_owned()))) {
            labels.push(Label::Path(label.to_owned()));
            body = format!("{head}.");
            suffix = true;
        }
    }
    if labels.is_empty() {
        let trimmed = no_period(&body);
        if let Some(head) = trimmed.strip_suffix(" is false)") {
            if let Some((text, condition)) = head.rsplit_once(" (on the path where ") {
                labels.push(Label::Path(format!("condition false: {condition} is false")));
                body = format!("{text}.");
                suffix = true;
            }
        }
    }
    if labels.is_empty() {
        let trimmed = no_period(&body).to_owned();
        if let Some(head) = trimmed.strip_suffix(" path)") {
            if let Some(i) = head.rfind(" (on the ") {
                let label = &head[i + " (on the ".len()..];
                if is_label(label) && find_top(label, "(").is_none() {
                    labels.push(Label::Path(label.to_owned()));
                    body = format!("{}.", &head[..i]);
                    suffix = true;
                }
            }
        }
    }
    // A path's note says once that it depends on the path (c9_05).
    if !labels.is_empty() {
        if let Some(rest) = body.strip_prefix("Depending on the path, ") { body = upper_first(rest); }
    }
    (labels, body, suffix)
}

fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

fn render(note: &Note) -> String {
    let paths: Vec<String> = note.labels.iter().filter_map(|l| match l { Label::Path(p) => Some(p.clone()), _ => None }).collect();
    let phrases: Vec<String> = note.labels.iter().filter_map(|l| match l { Label::Phrase(p, _) => Some(p.clone()), _ => None }).collect();
    let comma = matches!(note.labels.as_slice(), [Label::Phrase(_, true)]);
    // (D71.3: the path of an `if` without `else` is named by its clause,
    // after the written arms': "On the If let path and the path where the
    // pattern doesn't match: …"; alone, "If the pattern doesn't match: …".)
    let cases: Vec<String> = paths.iter().filter_map(|p| crate::svg_generator::data::no_else_case(p).map(str::to_owned)).collect();
    let no_else = (!cases.is_empty()).then(|| cases.join(" or "));
    let paths: Vec<String> = paths.iter().filter(|p| crate::svg_generator::data::no_else_case(p).is_none()).cloned().collect();
    let text = match (paths.as_slice(), phrases.as_slice(), no_else) {
        ([], [], Some(case)) if note.suffix => format!("{} (on the path where {case}).", no_period(&note.body)),
        (_, _, Some(case)) => {
            let lead = match paths.len() {
                0 => format!("If {case}"),
                1 => format!("On the {} path and the path where {case}", paths[0]),
                _ => format!("On the {} paths and the path where {case}", and_list(&paths)),
            };
            let rest = phrases.iter().map(|p| format!(", and {}", lower_first(p))).collect::<String>();
            format!("{lead}{rest}: {}", note.body)
        }
        ([], [], None) => note.body.clone(),
        ([one], [], None) if note.suffix => format!("{} (on the {one} path).", no_period(&note.body)),
        ([], [one], None) if comma => format!("{one}, {}", lower_first(&note.body)),
        _ => {
            let mut parts = Vec::new();
            match paths.len() {
                0 => {}
                1 => parts.push(format!("On the {} path", paths[0])),
                _ => parts.push(format!("On the {} paths", and_list(&paths))),
            }
            parts.extend(phrases);
            let head = parts.iter().enumerate()
                .map(|(i, p)| if i == 0 { p.clone() } else { format!(", and {}", lower_first(p)) }).collect::<String>();
            format!("{head}: {}", note.body)
        }
    };
    if note.bullet { format!("{BULLET}{text}") } else { text }
}

/// The code span `text` starts with, and what follows it.
fn lead_name(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix(O)?;
    let end = rest.find(C)?;
    Some((&rest[..end], &rest[end + C.len_utf8()..]))
}

fn code(name: &str) -> String { format!("{O}{name}{C}") }

/// The caller's-loan hold end the other end notes restate (D14): the
/// holder it names.
fn caller_hold_end(body: &str) -> Option<(String, bool)> {
    let (name, rest) = lead_name(body)?;
    let rest = no_period(rest);
    let last_use = rest.strip_prefix("'s last use of the caller's ").and_then(|r| r.strip_suffix("reference in this function; the caller's borrow continues at least until the call returns")).is_some();
    let stops = rest == " stops using its reference derived from the caller's borrow; the caller's borrow continues at least until the call returns";
    (last_use || stops).then(|| (name.to_owned(), last_use))
}

/// The notes a caller's-loan hold end of `name` states in full: that
/// the holder stops using its reference here, that this is its last use
/// on the path, that the caller's borrow goes on.
fn restates_caller_hold_end(body: &str, name: &str, last_use: bool) -> bool {
    let n = code(name);
    let body = no_period(body);
    body == format!("{n} stops using its shared reference; the caller's value stays borrowed")
        || body == format!("{n} stops using its mutable reference; the caller's value stays borrowed")
        || body == format!("{n} stops using this reference; the caller's value stays borrowed")
        || last_use && body == format!("This is the last use of this reference in {n} on this path")
        || body == "The loan continues through another holder"
}

/// A formatting macro's borrow (`println!` borrows `x` for formatting
/// through an implicit shared reference, so `x` isn't moved): the macro
/// and the place.
fn formatting_borrow(body: &str) -> Option<(String, String)> {
    let (call, rest) = lead_name(body)?;
    let rest = rest.strip_prefix(" borrows ")?;
    let (place, rest) = lead_name(rest)?;
    let tail = format!(" for formatting through an implicit shared reference, so {} isn't moved", code(place));
    (no_period(rest) == tail).then(|| (call.to_owned(), place.to_owned()))
}

/// A lend to `call` of `place` ("`x`'s resource is immutably borrowed by
/// `f`; `x` is read-only while the borrow is live"): what it says after
/// the lend, if anything.
fn lend_to(body: &str, place: &str, call: &str) -> Option<String> {
    let body = no_period(body);
    let rest = body.strip_prefix(&code(place))?;
    let rest = ["'s resource is ", "'s value is ", " is "].iter().find_map(|p| rest.strip_prefix(p))?;
    let rest = ["immutably borrowed by ", "mutably borrowed by ", RESERVED_BY].iter().find_map(|p| rest.strip_prefix(p))?;
    let rest = rest.strip_prefix(&code(call))?;
    if rest.is_empty() { return Some(String::new()); }
    rest.strip_prefix("; ").or_else(|| rest.strip_prefix(": ")).map(str::to_owned)
}

/// CR12: a two-phase borrow's lend, "`v`'s resource is reserved for a
/// mutable borrow by `push`: …" (`hover_messages::event_dot_reserved_lend`).
const RESERVED_BY: &str = "reserved for a mutable borrow by ";

/// A lend of what a reference points to ("The value `x` points to is
/// immutably borrowed by `len`"), to `call` through `place`.
fn pointee_lend_to(body: &str, place: &str, call: &str) -> Option<String> {
    let body = no_period(body);
    let rest = ["The value ", "The resource "].iter().find_map(|p| body.strip_prefix(p))?;
    let rest = rest.strip_prefix(&code(place))?;
    let rest = [" points to is immutably borrowed by ", " points to is mutably borrowed by ", " points to is reserved for a mutable borrow by "]
        .iter().find_map(|p| rest.strip_prefix(p))?;
    let rest = rest.strip_prefix(&code(call))?;
    let rest = rest.strip_prefix(&format!(" through {}", code(place))).unwrap_or(rest);
    if rest.is_empty() { return Some(String::new()); }
    rest.strip_prefix("; ").or_else(|| rest.strip_prefix(": ")).map(str::to_owned)
}

/// A pass by reference to a method ("`p` is passed to `x` by shared
/// reference (as self, implicitly borrowed)", "A shared reference through
/// `x` is passed to `len` (as self). `len` may read through it"): the
/// place and the call.
fn method_pass(body: &str) -> Option<(String, String, bool)> {
    let body = no_period(body);
    if let Some(rest) = ["A shared reference through ", "A mutable reference through "].iter().find_map(|p| body.strip_prefix(p)) {
        let (place, rest) = lead_name(rest)?;
        let rest = rest.strip_prefix(" is passed to ")?;
        let (call, rest) = lead_name(rest)?;
        let may = [" may read through it", " may read or write through it"];
        let rest = rest.strip_prefix(" (as self). ")?.strip_prefix(&code(call))?;
        return may.contains(&rest).then(|| (place.to_owned(), call.to_owned(), true));
    }
    let (place, rest) = lead_name(body)?;
    let rest = rest.strip_prefix(" is passed to ")?;
    let (call, rest) = lead_name(rest)?;
    [" by shared reference (as self, implicitly borrowed)", " by mutable reference (as self, implicitly borrowed)"].contains(&rest)
        .then(|| (place.to_owned(), call.to_owned(), false))
}

/// "Copy from `34` to element 0 of `v`": the source, the index and the
/// container.
fn element_copy(body: &str) -> Option<(String, usize, String)> {
    let rest = no_period(body).strip_prefix("Copy from ")?;
    let (from, rest) = lead_name(rest)?;
    let rest = rest.strip_prefix(" to element ")?;
    let (index, rest) = rest.split_once(" of ")?;
    let (to, tail) = lead_name(rest)?;
    if !tail.is_empty() { return None; }
    Some((from.to_owned(), index.parse().ok()?, to.to_owned()))
}

/// A note's sentences (split after a period outside a code span).
fn sentences(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    let chars: Vec<(usize, char)> = body.char_indices().collect();
    for (k, &(i, ch)) in chars.iter().enumerate() {
        match ch {
            O => depth += 1,
            C => depth -= 1,
            '.' if depth == 0 => {
                // (A sentence's period: a space, then a capital or a code span.)
                if chars.get(k + 1).is_some_and(|&(_, c)| c == ' ') && chars.get(k + 2).is_some_and(|&(_, c)| c.is_ascii_uppercase() || c == O) {
                    out.push(body[start..=i].trim().to_owned());
                    start = i + 1;
                }
            }
            _ => {}
        }
    }
    let last = body[start..].trim();
    if !last.is_empty() { out.push(last.to_owned()); }
    out
}

fn norm(sentence: &str) -> String {
    upper_first(no_period(sentence))
}

/// D41.1: a tooltip's notes without those about a macro's own panicking
/// leg (`single::PANIC_LEG`, written only while `RV_UNWIND_NOTES` is off).
/// A tooltip that would say nothing else keeps them.
pub(crate) fn without_panic_legs(lines: Vec<String>) -> Vec<String> {
    let (open, close) = super::timeline_panel::single::PANIC_LEG;
    if !lines.iter().any(|l| l.contains(open)) { return lines; }
    let cut = |l: &str| {
        let mut out = String::new();
        let mut rest = l;
        while let Some(i) = rest.find(open) {
            out.push_str(&rest[..i]);
            rest = rest[i..].find(close).map_or("", |j| &rest[i + j + close.len_utf8()..]);
        }
        out.push_str(rest);
        out
    };
    let kept: Vec<String> = lines.iter().map(|l| cut(l)).filter(|l| !l.trim().is_empty() && l.trim() != BULLET.trim()).collect();
    if kept.is_empty() { return lines.iter().map(|l| l.replace([open, close], "")).collect(); }
    kept
}

/// The notes of one tooltip (its `&lt;br&gt;`-separated lines), each fact
/// stated once. A tooltip with markup it doesn't know is left as it is.
pub(crate) fn consolidate(lines: Vec<String>) -> Vec<String> {
    let marked: Vec<String> = lines.iter().map(|l| mark(l)).collect();
    if marked.iter().any(|l| l.contains("&lt;span") || l.contains("&lt;/span")) { return lines; }
    let mut notes: Vec<Note> = marked.iter().filter(|l| !l.trim().is_empty()).map(|l| {
        let (bullet, text) = match l.strip_prefix(BULLET) { Some(rest) => (true, rest), None => (false, l.as_str()) };
        let (labels, body, suffix) = parse(text);
        Note { bullet, labels, body, suffix }
    }).collect();
    let before = notes.len();
    let original: Vec<&String> = marked.iter().filter(|l| !l.trim().is_empty()).collect();
    subsume(&mut notes);
    join_element_copies(&mut notes);
    drop_repeated_sentences(&mut notes);
    merge_paths(&mut notes);
    collapse_roles(&mut notes);
    // (One note left of several is no list.)
    if before > 1 && notes.len() == 1 && notes[0].bullet { notes[0].bullet = false; }
    // (bkfix2 5, Book c10_01 item@L6: notes all on one path name it once,
    // as the list's lead-in, "If the condition is false:", then the notes.)
    let hoist = notes.len() > 1 && notes.iter().all(|n| n.bullet && !n.suffix && !n.labels.is_empty() && n.key() == notes[0].key());
    let lead = hoist.then(|| {
        const MARK: &str = "\u{0}";
        let head = render(&Note { bullet: false, labels: notes[0].labels.clone(), body: MARK.to_owned(), suffix: false });
        let head = head.split(MARK).next().unwrap_or("").trim_end().trim_end_matches([',', ':']).to_owned();
        for n in notes.iter_mut() { n.labels.clear(); }
        format!("{head}:")
    });
    let out: Vec<String> = lead.into_iter().chain(notes.iter().map(render)).collect();
    // (Nothing to merge: the lines as they were written.)
    if out.len() == original.len() && out.iter().zip(&original).all(|(a, b)| a == *b) { return lines; }
    out.iter().map(|n| unmark(n)).collect()
}

/// Whether note `a`'s path covers note `b`'s: the same path, or every
/// path (`a` has no label) where `b`'s path is an arm's. A test's edge
/// ("If the guard `x < 0` is false") stays named: an end there is
/// another end than the row's own (G3).
fn covers(a: &Note, b: &Note) -> bool {
    a.key() == b.key() || a.labels.is_empty() && arms_only(b)
}

fn arms_only(note: &Note) -> bool {
    // (A path written after its note, "… (on the `If` path)", is the
    // producer's narrower statement beside an unlabelled one: both stay.)
    !note.suffix && note.labels.iter().all(|l| matches!(l, Label::Path(_)))
}

/// vfix5: whether a note's only qualifier is a `&&`/`||` part's test, "If
/// `c` is true" (CR23, `release_ends::chain_path`'s words), not a guard's
/// edge (G3) or a let chain's parts ("If `o` matches `Some(x)` and …").
fn chain_test_only(note: &Note) -> bool {
    !note.suffix && !note.labels.is_empty() && note.labels.iter().all(|l| matches!(l, Label::Phrase(p, false)
        if p.starts_with("If ") && !p.starts_with("If the guard") && !p.contains(" matches ") && (p.ends_with(" is true") || p.ends_with(" is false"))))
}

fn subsume(notes: &mut Vec<Note>) {
    let mut gone = vec![false; notes.len()];
    // A caller's loan's hold end, said three or four ways (D14, D40.2).
    for i in 0..notes.len() {
        let Some((name, last_use)) = caller_hold_end(&notes[i].body) else { continue };
        for j in 0..notes.len() {
            if j != i && !gone[j] && covers(&notes[i], &notes[j]) && restates_caller_hold_end(&notes[j].plain_body(), &name, last_use) { gone[j] = true; }
        }
    }
    // A reference returned to the caller: "x passes its reference to the
    // caller; the borrow continues in the returned value" says the loan
    // continues; "A reference from x is returned to the caller; the data
    // it points to is not copied" says "x is returned to the caller. The
    // reference itself is transferred; …".
    for i in 0..notes.len() {
        let body = notes[i].plain_body().to_owned();
        if let Some((name, rest)) = lead_name(&body) {
            if rest.starts_with(" passes its reference to the caller; the borrow continues") {
                for j in 0..notes.len() {
                    if j != i && !gone[j] && covers(&notes[i], &notes[j]) && notes[j].plain_body() == "The loan continues through another holder" { gone[j] = true; }
                }
            }
            let _ = name;
        }
        if let Some(rest) = body.strip_prefix("A reference from ") {
            if let Some((name, tail)) = lead_name(rest) {
                if tail == " is returned to the caller; the data it points to is not copied" {
                    let restated = format!("{} is returned to the caller. The reference itself is transferred; the data it points to is not copied", code(name));
                    for j in 0..notes.len() {
                        if j != i && !gone[j] && covers(&notes[i], &notes[j]) && notes[j].plain_body() == restated { gone[j] = true; }
                    }
                }
            }
        }
    }
    // Two notes of one effect, each kept whole as a sentence of one note,
    // where the earlier of them was (a test of a later row's order, or a
    // mark found by its first sentence, still finds them).
    // (Where `keep` was: the lend's place in the effects' order.)
    fn join(notes: &mut [Note], gone: &mut [bool], keep: usize, other: usize) {
        let (first, second) = (keep.min(other), keep.max(other));
        let (x, y) = (no_period(&notes[first].body).to_owned(), notes[second].body.clone());
        notes[keep].body = format!("{x}. {}", upper_first(&y));
        gone[other] = true;
    }
    // A formatting macro's borrow (`println!` borrows `x` for formatting
    // through an implicit shared reference) and the transfer of that
    // reference ("A shared reference to `x` is passed to `println!`"): one
    // note.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let Some((call, place)) = formatting_borrow(&notes[i].body) else { continue };
        let pass = format!("A shared reference to {} is passed to {}", code(&place), code(&call));
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key()
            && (notes[j].plain_body() == pass || notes[j].plain_body().starts_with(&format!("{pass}. ")))) {
            join(notes, &mut gone, i, j);
        }
        // (And the lend to it, "`x` is immutably borrowed by `println!`; `x`
        // is read-only while the borrow is live", first.)
        let i = (0..notes.len()).find(|&k| !gone[k] && formatting_borrow(sentences(&notes[k].body).first().map_or("", |s| s.as_str())).is_some_and(|f| f == (call.clone(), place.clone()))).unwrap_or(i);
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key() && lend_to(&notes[j].plain_body(), &place, &call).is_some()) {
            join(notes, &mut gone, j, i);
        }
    }
    // A method call's receiver: the lend to the call and the pass to it
    // say one borrow.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let Some((place, call, through)) = method_pass(&notes[i].plain_body()) else { continue };
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key()
            && if through { pointee_lend_to(&notes[j].plain_body(), &place, &call).is_some() } else { lend_to(&notes[j].plain_body(), &place, &call).is_some() }) {
            // (Where the lend was.)
            join(notes, &mut gone, j, i);
        }
    }
    // A holder's stop and its last use, on one path: "x stops using its
    // shared reference; the borrow continues: …" and "This is the last use
    // of this reference in x on this path".
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let body = notes[i].plain_body().to_owned();
        let Some((name, rest)) = lead_name(&body) else { continue };
        if !["its shared reference; ", "its mutable reference; ", "this reference; "].iter().any(|w| rest.starts_with(&format!(" stops using {w}"))) { continue; }
        let last = format!("This is the last use of this reference in {} on this path", code(name));
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key() && notes[j].plain_body() == last) {
            join(notes, &mut gone, i, j);
        }
    }
    // A reference returned to the caller, said as a return and as the
    // holder passing it on: one note ("A reference from `x` is returned to
    // the caller; the data it points to is not copied; the borrow
    // continues in the returned value").
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let body = notes[i].plain_body().to_owned();
        let Some((name, tail)) = body.strip_prefix("A reference from ").and_then(lead_name) else { continue };
        if tail != " is returned to the caller; the data it points to is not copied" { continue; }
        let passes = format!("{} passes its reference to the caller; ", code(name));
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key() && notes[j].plain_body().starts_with(&passes)) {
            let rest = notes[j].plain_body()[passes.len()..].to_owned();
            gone[j] = true;
            notes[i].body = format!("{body}; {rest}.");
        }
    }
    // What a reference refers to, said as its borrow and as its state:
    // "`s` immutably borrows the `Some` payload of `opt`" and "`s` is a
    // shared reference to the `Some` payload of `opt`" (the borrow kept);
    // "… is a shared reference to the caller's value (initially the
    // `Write` payload of `*self`)" says more (the state kept).
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let body = notes[i].plain_body().to_owned();
        let Some((name, rest)) = lead_name(&body) else { continue };
        let Some((kind, what)) = [(" is a shared reference to ", " immutably borrows "), (" is a mutable reference to ", " mutably borrows ")]
            .into_iter().find_map(|(k, said)| rest.strip_prefix(k).map(|w| (said, w))) else { continue };
        let initially = what.strip_suffix(')').and_then(|w| w.rsplit_once(" (initially ")).map(|(_, first)| first);
        for j in 0..notes.len() {
            if j == i || gone[j] || !covers(&notes[j], &notes[i]) && !covers(&notes[i], &notes[j]) { continue; }
            let other = notes[j].plain_body();
            if other == format!("{}{kind}{what}", code(name)) { gone[i] = true; break; }
            if initially.is_some_and(|first| other == format!("{}{kind}{first}", code(name))) { gone[j] = true; }
        }
    }
    // What a reference borrows, said generically and by its place ("`s`
    // immutably borrows a resource", "`s` immutably borrows the `Some`
    // payload of `opt`"): one note, both sentences (the first says what
    // kind of value it is).
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let body = notes[i].plain_body();
        let Some((name, rest)) = lead_name(&body) else { continue };
        let Some(kind) = [" immutably borrows ", " mutably borrows "].into_iter().find(|k| rest.starts_with(k)) else { continue };
        if !matches!(&rest[kind.len()..], "a value" | "a resource") { continue; }
        let specific = format!("{}{kind}", code(name));
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key() && {
            let other = notes[j].plain_body();
            other.starts_with(&specific) && !matches!(&other[specific.len()..], "a value" | "a resource") && sentences(&other).len() == 1
        }) {
            join(notes, &mut gone, i, j);
        }
    }
    // A borrow's end said as the place being free again (or as the end of
    // one borrow of several) and as the loan no longer restricting it:
    // "`a`'s value is no longer immutably borrowed" and "The shared borrow
    // of `a` ends, so that loan no longer restricts access. Ending the
    // borrow does not move the borrowed data": one note, both sentences.
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let first = sentences(&notes[i].body).first().map(|s| upper_first(no_period(s))).unwrap_or_default();
        let Some((name, rest)) = lead_name(&first) else {
            if let Some(n) = first.strip_prefix("This borrow ends, but another loan of ").and_then(|r| r.strip_suffix(" is still live")).and_then(lead_name).map(|(n, _)| n.to_owned()) {
                let ends = format!("The shared borrow of {} ends, so that loan no longer restricts access", code(&n));
                if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key() && notes[j].plain_body().starts_with(&ends)) {
                    join(notes, &mut gone, i, j);
                }
            }
            continue;
        };
        let rest = rest.strip_prefix("'s value").or_else(|| rest.strip_prefix("'s resource")).unwrap_or(rest);
        let kind = match rest { " is no longer immutably borrowed" => "shared", " is no longer mutably borrowed" => "mutable", _ => continue };
        let ends = format!("The {kind} borrow of {} ends, so that loan no longer restricts access", code(name));
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key()
            && (notes[j].plain_body() == ends || notes[j].plain_body() == format!("{ends}. Ending the borrow does not move the borrowed data"))) {
            join(notes, &mut gone, i, j);
        }
    }
    // bkfix2 7: a store through a reference to its whole referent, "`v[_]`
    // is modified through `i` (at `*i`)", beside what the reference refers
    // to, "`i` is a mutable reference to an element of `v`": one note,
    // naming the referent as the reference's note does ("An element of `v`
    // is modified through `i` (at `*i`)").
    for i in 0..notes.len() {
        if gone[i] { continue; }
        let body = notes[i].plain_body();
        let Some((r, what)) = lead_name(&body).and_then(|(r, rest)| Some((r.to_owned(), rest.strip_prefix(" is a mutable reference to ")?.to_owned()))) else { continue };
        if what.contains("(initially") || what.starts_with("the caller's") || sentences(&body).len() != 1 { continue; }
        let tail = format!(" is modified through {} (at {})", code(&r), code(&format!("*{r}")));
        // (The written place's words, after any lead-in, "When this
        // assignment runs, ": "the value at `*i`", or a place's name.)
        let subject = |body: &str| -> Option<usize> {
            let head = no_period(body).strip_suffix(tail.as_str())?;
            let at = format!("he value at {}", code(&format!("*{r}")));
            if let Some(lead) = head.strip_suffix(at.as_str()) { return Some(lead.len().saturating_sub(1)); }
            let open = head.rfind(O)?;
            (head.ends_with(C) && !head[open..].contains(' ')).then_some(open)
        };
        if let Some(j) = (0..notes.len()).find(|&j| j != i && !gone[j] && notes[j].key() == notes[i].key()
            && subject(&notes[j].body).is_some() && sentences(&notes[j].body).len() == 1) {
            let at = subject(&notes[j].body).expect("checked");
            let lead = notes[j].body[..at].to_owned();
            notes[j].body = format!("{lead}{}{tail}.", if lead.is_empty() { upper_first(&what) } else { what.clone() });
            gone[i] = true;
        }
    }
    let mut k = 0;
    notes.retain(|_| { let keep = !gone[k]; k += 1; keep });
}

/// A macro's elements copied in one by one (`vec![1, 2, 3]`): one note.
fn join_element_copies(notes: &mut Vec<Note>) {
    let mut i = 0;
    while i < notes.len() {
        let Some((first, start, to)) = element_copy(&notes[i].body) else { i += 1; continue };
        let key = notes[i].key();
        let mut sources = vec![first];
        let mut j = i + 1;
        while let Some((from, index, other)) = notes.get(j).filter(|n| n.key() == key).and_then(|n| element_copy(&n.body)) {
            if other != to || index != start + sources.len() { break; }
            sources.push(from);
            j += 1;
        }
        if sources.len() >= 3 {
            // (Each element named whole, "element 1 of `v`": what the census
            // and a student read as the destination.)
            let list = and_list(&sources.iter().enumerate().map(|(k, s)| format!("{} to element {} of {}", code(s), start + k, code(&to))).collect::<Vec<_>>());
            notes[i].body = format!("Copy from {list}.");
            notes.drain(i + 1..j);
        }
        i += 1;
    }
}

/// A sentence the tooltip already stated on the same path, or on every
/// path, is not stated again (c10_03, c15_05, c4_10, m_03).
fn drop_repeated_sentences(notes: &mut Vec<Note>) {
    let mut said: Vec<(String, String)> = Vec::new();
    let payload_gone = notes.iter().any(|n| n.body.contains("no payload remains to drop"));
    // (A sentence a note with no label states, on every path: not repeated
    // after another note's statement on one path.)
    let everywhere: Vec<String> = notes.iter().filter(|n| n.labels.is_empty()).flat_map(|n| sentences(&n.body)).map(|s| norm(&s)).collect();
    let all: Vec<String> = notes.iter().flat_map(|n| sentences(&n.body)).map(|s| norm(&s)).collect();
    let moved_payload = all.iter().any(|s| s.starts_with("For ") && s.contains(" payload was moved out"));
    let nothing_dropped = all.iter().any(|s| s == "No resource is dropped");
    for note in notes.iter_mut() {
        let key = note.key();
        let arms = arms_only(note);
        let test = chain_test_only(note);
        let parts = sentences(&note.body);
        let mut kept = Vec::new();
        for (k, s) in parts.into_iter().enumerate() {
            let n = norm(&s);
            if k > 0 && !note.labels.is_empty() && everywhere.contains(&n) { continue; }
            // (vfix5: on a row where one path runs a `&&`'s right side and
            // the other doesn't, `let ok = c && consume(s)`, a statement
            // both paths make, "`ok` is bound to a copyable value", is said
            // once, with no condition: it holds either way.)
            if test && everywhere.contains(&n) { continue; }
            // (c6_08: with "no payload remains to drop", the same nothing
            // said of the value and of the resource.)
            if payload_gone && (n == "No resource is dropped" || lead_name(n.strip_prefix("No value inside ").unwrap_or(""))
                .is_some_and(|(_, rest)| rest == " remains to drop here")) { continue; }
            // (c6_08: a value moved out of a place, said of the value inside,
            // of what remains and of the payload: "A value inside `s` was
            // moved out earlier", "No value inside `s` remains to drop here"
            // beside "For `Some`, the `String` payload was moved out" and "No
            // resource is dropped".)
            if moved_payload && (lead_name(n.strip_prefix("A value inside ").unwrap_or("")).is_some_and(|(_, rest)| rest == " was moved out earlier")
                || nothing_dropped && lead_name(n.strip_prefix("No value inside ").unwrap_or("")).is_some_and(|(_, rest)| rest == " remains to drop here")) { continue; }
            if said.iter().any(|(k, t)| (k.is_empty() && arms || *k == key) && *t == n) { continue; }
            said.push((key.clone(), n));
            kept.push(s);
        }
        note.body = kept.join(" ");
    }
    notes.retain(|n| !n.body.trim().is_empty());
}

/// lfO (D63, the bullet collapse): a crowded mark (more than four notes)
/// states each role of its place's once, as one note of the sentences the
/// producers wrote: what the place is and what it refers to; the end of a
/// lend to a call (that the place is no longer borrowed, when the call
/// returns); the place's own last use, hand-off and scope end. The lend
/// itself, the place's own borrow's end (its lender ends that note, as
/// REL.F2 reads it), notes on other paths, a second note of one kind and
/// any note it doesn't recognize stay as they are. Every sentence is kept.
/// (nrfix5, Book c8_04 i@L4: a lend's end is one note on a mark of any
/// size, "`i` is no longer immutably borrowed. This borrow ends when
/// `println!` returns."; the other roles are joined only on crowded marks.)
fn collapse_roles(notes: &mut Vec<Note>) {
    if notes.len() < 2 { return; }
    let crowded = notes.len() > 4;
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
    enum Role { State, LendEnd, Hold }
    // (A note's role, its kind within the role, the place it is about,
    // and the call it names.)
    struct Of { role: Role, kind: &'static str, place: String, call: Option<String> }
    let of = |body: &str| -> Option<Of> {
        let body = no_period(body);
        let none = |role, kind| Some(Of { role, kind, place: String::new(), call: None });
        if body == "The caller's borrow continues at least until the call returns" { return none(Role::Hold, "caller"); }
        if body.starts_with("A reference here is no longer used, but the borrow goes on through another reference") { return none(Role::Hold, "handoff"); }
        if let Some(rest) = body.strip_prefix("This is the last use of this reference in ").or_else(|| body.strip_prefix("This is the last use of this value in ")) {
            let (x, tail) = lead_name(rest)?;
            return (tail == " on this path").then(|| Of { role: Role::Hold, kind: "last_use", place: x.to_owned(), call: None });
        }
        if let Some(rest) = body.strip_prefix("This borrow ends when ") {
            let (c, tail) = lead_name(rest)?;
            return (tail == " returns").then(|| Of { role: Role::LendEnd, kind: "when", place: String::new(), call: Some(c.to_owned()) });
        }
        for kind in ["For the shared borrow of ", "For the mutable borrow of "] {
            if let Some(rest) = body.strip_prefix(kind) {
                let (x, tail) = lead_name(rest)?;
                let (_, tail) = tail.split_once(": this borrow ends when ")?;
                let (c, tail) = lead_name(tail)?;
                return (tail == " returns").then(|| Of { role: Role::LendEnd, kind: "when", place: x.to_owned(), call: Some(c.to_owned()) });
            }
        }
        for kind in ["For the caller's shared borrow: ", "For the caller's mutable borrow: "] {
            if let Some(rest) = body.strip_prefix(kind) {
                let (_, tail) = lead_name(rest)?;
                return (tail == " uses this borrow for the last time here").then(|| none(Role::Hold, "caller_last")).flatten();
            }
        }
        let (x, rest) = lead_name(body)?;
        let place = x.to_owned();
        let after = rest.strip_prefix("'s resource").or_else(|| rest.strip_prefix("'s value")).unwrap_or(rest);
        if matches!(after, " is no longer immutably borrowed" | " is no longer mutably borrowed") {
            return Some(Of { role: Role::LendEnd, kind: "free", place, call: None });
        }
        let kind = if rest.starts_with(" immutably borrows ") || rest.starts_with(" mutably borrows ") { "borrows" }
            else if rest == " is bound to a copyable value" { "copyable" }
            else if rest.starts_with(" is a shared reference to ") || rest.starts_with(" is a mutable reference to ") { "refers" }
            else if rest == " goes out of scope" { return Some(Of { role: Role::Hold, kind: "scope", place, call: None }); }
            else if rest.starts_with("'s immutable borrow ends") || rest.starts_with("'s mutable borrow ends")
                || (rest.starts_with("'s immutable borrow of ") || rest.starts_with("'s mutable borrow of ")) && rest.ends_with(" ends") {
                return Some(Of { role: Role::Hold, kind: "ends", place, call: None });
            }
            else { return None };
        Some(Of { role: Role::State, kind, place, call: None })
    };
    let roles: Vec<Option<Of>> = notes.iter().map(|n| of(&n.body)).collect();
    // (The place the mark is about: the one its notes name most.)
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for o in roles.iter().flatten() { if !o.place.is_empty() { *counts.entry(o.place.as_str()).or_default() += 1; } }
    let Some(place) = counts.iter().max_by_key(|(_, n)| **n).map(|(x, _)| (*x).to_owned()) else { return };
    // (The call the place is lent to, where one lend names it: its end's
    // notes go together only with that call's. CR48: a lend to a construct,
    // "the indexing", beside one to a call, `v[index(&v)]`, is a second
    // lend, and which of them a "no longer borrowed" note ends isn't said.)
    let calls: BTreeSet<String> = notes.iter().filter_map(|n| {
        let body = n.plain_body();
        let (x, rest) = lead_name(&body)?;
        if x != place { return None; }
        let by = ["'s resource is ", "'s value is ", " is "].iter().find_map(|p| rest.strip_prefix(p))
            .and_then(|r| ["immutably borrowed by ", "mutably borrowed by ", RESERVED_BY].iter().find_map(|p| r.strip_prefix(p)))?;
        // (A two-phase lend's reservation, "by the call to `push`", is the
        // same call's.)
        let by = by.strip_prefix("the call to ").unwrap_or(by);
        Some(lead_name(by).map_or_else(String::new, |(c, _)| c.to_owned()))
    }).collect();
    let call = (calls.len() == 1).then(|| calls.into_iter().next()).flatten();
    // (Each group's members, by role and path, in note order.)
    let mut groups: BTreeMap<(Role, String), Vec<usize>> = BTreeMap::new();
    for (i, o) in roles.iter().enumerate() {
        let Some(o) = o else { continue };
        if !o.place.is_empty() && o.place != place { continue; }
        if o.role == Role::LendEnd && (call.is_none() || o.call.is_some() && o.call != call) { continue; }
        // (The place's own borrow's end stays a note of its own: the notes
        // are read by their first clause, and its lender ends it, REL.F2.)
        if o.kind == "ends" { continue; }
        if !crowded && o.role != Role::LendEnd { continue; }
        let members = groups.entry((o.role, notes[i].key())).or_default();
        // (One note of a kind per group.)
        if members.iter().any(|&m| roles[m].as_ref().is_some_and(|x| x.kind == o.kind)) { continue; }
        members.push(i);
    }
    let mut gone = vec![false; notes.len()];
    for ((role, _), mut members) in groups {
        if members.len() < 2 { continue; }
        // (A lend's end: the place no longer borrowed, first.)
        if role == Role::LendEnd { members.sort_by_key(|&m| (roles[m].as_ref().is_some_and(|o| o.kind != "free"), m)); }
        let first = *members.iter().min().expect("members");
        let body = members.iter().map(|&m| no_period(&notes[m].body).to_owned()).enumerate()
            .map(|(k, b)| if k == 0 { b } else { upper_first(&b) }).collect::<Vec<_>>().join(". ") + ".";
        notes[first].body = body;
        for &m in &members { if m != first { gone[m] = true; } }
    }
    let mut k = 0;
    notes.retain(|_| { let keep = !gone[k]; k += 1; keep });
}

/// A note stated on several paths: once, naming them (D40.2); also
/// stated with no path, it holds on every path and keeps no label.
/// `a` with no path and `b` on a guard's false edge, both a borrow's end:
/// the guard's test.
fn guard_edge(a: &Note, b: &Note) -> Option<String> {
    if !a.labels.is_empty() || a.suffix || b.suffix || !a.body.contains("no longer") { return None; }
    let [Label::Phrase(p, false)] = b.labels.as_slice() else { return None };
    p.strip_prefix("If the guard ")?.strip_suffix(" is false").map(str::to_owned)
}

fn merge_paths(notes: &mut Vec<Note>) {
    let mut out: Vec<Note> = Vec::new();
    for note in notes.drain(..) {
        let body = norm(&note.body);
        // (lfG1, Book review c5_09: a path and a condition, "On an outgoing
        // branch" and "If `a > b` is true", are alternative paths; joined,
        // "On an outgoing branch, and if … is true", they read as one path
        // where both hold. Each keeps its own line. Paths alone list as "On
        // the If and Else paths", "On … , and on …", true on each.)
        if let Some(prev) = out.iter_mut().find(|p| norm(&p.body) == body
            && (!p.labels.is_empty() && !note.labels.is_empty() && (p.key() == note.key() || p.labels.iter().chain(&note.labels)
                    .all(|l| matches!(l, Label::Path(_)) || matches!(l, Label::Phrase(text, _) if text.starts_with("On "))))
                || arms_only(p) && arms_only(&note)
                || guard_edge(p, &note).is_some() || guard_edge(&note, p).is_some())) {
            // (bkfix2 3, Book c6_10 n@L4: a borrow's end stated with no path
            // and again on a guard's false edge, "If the guard `x < 0` is
            // false: …", ends on both ways out of the guard: one note,
            // naming it, F2.)
            if let Some(test) = guard_edge(prev, &note).or_else(|| guard_edge(&note, prev)) {
                prev.labels.clear();
                prev.suffix = false;
                prev.body = format!("{} on either path out of the guard {test}.", no_period(&prev.body));
                continue;
            }
            if prev.key() != note.key() { prev.suffix = false; }
            if prev.labels.is_empty() || note.labels.is_empty() { prev.labels.clear(); }
            else {
                for l in note.labels {
                    if !prev.labels.iter().any(|p| p.key() == l.key()) { prev.labels.push(l); }
                }
            }
            continue;
        }
        out.push(note);
    }
    *notes = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str) -> String { format!("{SPAN_BEGIN}{name}{SPAN_END}") }

    #[test]
    fn paths_stated_once() {
        let x = c("x");
        let lines = vec![
            format!("• On the Else path: {x} stops using its shared reference; the caller's value stays borrowed."),
            format!("• On the Else path: This is the last use of this reference in {x} on this path."),
            format!("• On the If path: This is the last use of this reference in {x} on this path."),
            format!("• On the Else path: {x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"),
            format!("• On the If path: {x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"),
            format!("• On the {} path: Depending on the path, {x} is returned to the caller.", c("If")),
        ];
        let out = consolidate(lines);
        assert_eq!(out, vec![
            format!("• On the Else and If paths: {x}'s last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns"),
            format!("• On the {} path: {x} is returned to the caller.", c("If")),
        ]);
    }

    // crfix3 (D71.3): the implicit-else path's suffix, "(on the path where
    // the condition is false)", is a path like "(on the If path)": the same
    // note on both is stated once, naming both.
    #[test]
    fn implicit_else_suffix_merges_with_a_written_path() {
        let t = c("(temporary)");
        let lines = vec![
            format!("{t}, the temporary created by make(), is dropped here (on the If path)."),
            format!("{t}, the temporary created by make(), is dropped here (on the path where the condition is false)."),
        ];
        assert_eq!(consolidate(lines), vec![
            format!("On the If path and the path where the condition is false: {t}, the temporary created by make(), is dropped here."),
        ]);
        let alone = vec![format!("{t} is dropped here (on the path where the pattern doesn't match).")];
        assert_eq!(consolidate(alone.clone()), alone);
    }

    #[test]
    fn formatting_borrow_stated_once() {
        let (r, p) = (c("r"), c("println!"));
        let lines = vec![
            format!("• {r} is immutably borrowed by {p}; {r} is read-only while the borrow is live."),
            format!("• {p} borrows {r} for formatting through an implicit shared reference, so {r} isn't moved."),
            format!("• {r} is no longer immutably borrowed."),
            format!("• This borrow ends when {p} returns."),
            format!("• A shared reference to {r} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
        ];
        assert_eq!(consolidate(lines), vec![
            format!("• {r} is immutably borrowed by {p}; {r} is read-only while the borrow is live. {p} borrows {r} for formatting through an implicit shared reference, so {r} isn't moved. A shared reference to {r} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
            // (nrfix5, Book c8_04: the lend's end is one note on a small
            // mark too; it was two bullets.)
            format!("• {r} is no longer immutably borrowed. This borrow ends when {p} returns."),
        ]);
    }

    /// nrfix5: on a small mark, only a lend's end is joined; with no lend
    /// naming the call, "this borrow" isn't known to be the place's, and
    /// the notes stay apart.
    #[test]
    fn small_marks_join_only_a_known_lend_end() {
        let (r, p) = (c("r"), c("println!"));
        let lines = vec![
            format!("• {r} is no longer immutably borrowed."),
            format!("• This borrow ends when {p} returns."),
        ];
        assert_eq!(consolidate(lines.clone()), lines);
    }

    #[test]
    fn repeated_sentence_once_and_unknown_notes_kept() {
        let (a, b, p) = (c("a"), c("b"), c("println!"));
        let lines = vec![
            format!("• A shared reference to {a} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
            format!("• A shared reference to {b} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
            "• Something else.".to_owned(),
        ];
        assert_eq!(consolidate(lines), vec![
            format!("• A shared reference to {a} is passed to {p}. The reference itself is transferred; the data it points to is not copied."),
            format!("• A shared reference to {b} is passed to {p}."),
            "• Something else.".to_owned(),
        ]);
    }

    #[test]
    fn crowded_mark_states_each_role_once() {
        // (lfO: c8_03's third₂@L5, ten notes, six; every sentence kept.)
        let (t, p, v, some) = (c("third₂"), c("println!"), c("v"), c("Some(third)"));
        let lines = vec![
            format!("• {t} immutably borrows a value."),
            format!("• {t} is bound to a copyable value."),
            format!("• On the {some} path: Copy from the payload to {t}."),
            format!("• {t} is immutably borrowed by {p}; {t} is read-only while the borrow is live."),
            format!("• {t}'s immutable borrow ends; this is the borrow of {v}."),
            format!("• This is the last use of this reference in {t} on this path."),
            format!("• {t} is no longer immutably borrowed."),
            format!("• This borrow ends when {p} returns."),
            format!("• {t} goes out of scope."),
            format!("• {t} is a shared reference to an element of {v}."),
        ];
        assert_eq!(consolidate(lines), vec![
            format!("• {t} immutably borrows a value. {t} is bound to a copyable value. {t} is a shared reference to an element of {v}."),
            format!("• On the {some} path: Copy from the payload to {t}."),
            format!("• {t} is immutably borrowed by {p}; {t} is read-only while the borrow is live."),
            format!("• {t}'s immutable borrow ends; this is the borrow of {v}."),
            format!("• This is the last use of this reference in {t} on this path. {t} goes out of scope."),
            format!("• {t} is no longer immutably borrowed. This borrow ends when {p} returns."),
        ]);
    }

    #[test]
    fn construct_lend_beside_call_lend_keeps_ends_apart() {
        // (CR48: `v[index(&v)].len()`: the indexing's loan and index's.
        // After index returns, the indexing still borrows v: "no longer
        // borrowed" is the indexing's end, when len returns.)
        let (v, index, len) = (c("v"), c("index"), c("len"));
        let lines = vec![
            format!("• {v}'s resource is immutably borrowed by the indexing; {v} is read-only while the borrow is live."),
            format!("• {v}'s resource is immutably borrowed by {index}; {v} is read-only while the borrow is live."),
            format!("• This borrow ends, but another loan of {v} is still live."),
            format!("• {v} stays borrowed by the indexing."),
            format!("• This borrow ends when {index} returns."),
            format!("• {v}'s resource is no longer immutably borrowed."),
            format!("• This borrow ends when {len} returns."),
        ];
        assert_eq!(consolidate(lines.clone()), lines);
    }

    #[test]
    fn reservation_is_the_same_calls_lend() {
        // (A two-phase lend stated with its reservation: one call's.)
        let (q, put) = (c("q"), c("put"));
        let lines = vec![
            format!("• {q}'s resource is mutably borrowed by {put}; {q} can't be used while the borrow is live."),
            format!("• {q} is reserved for a mutable borrow by the call to {put}: until that call starts, {q} can still be read, but not changed or moved."),
            format!("• The mutable borrow of {q} ends."),
            format!("• {q}'s resource is no longer mutably borrowed."),
            format!("• This borrow ends when {put} returns."),
        ];
        let out = consolidate(lines);
        assert!(out.contains(&format!("• {q}'s resource is no longer mutably borrowed. This borrow ends when {put} returns.")), "{out:#?}");
    }

    #[test]
    fn different_qualifiers_are_both_named() {
        let s = c("self");
        let cond = c("self.width &gt; other.width");
        let lines = vec![
            format!("• On an outgoing branch, this is the last use of this reference in {s} on this path."),
            format!("• If {cond} is true: This is the last use of this reference in {s} on this path."),
        ];
        // (lfG1: two alternative paths, each stated on its own; never "On an
        // outgoing branch, and if … is true", which reads as one path.)
        assert_eq!(consolidate(lines), vec![
            format!("• On an outgoing branch, this is the last use of this reference in {s} on this path."),
            format!("• If {cond} is true: This is the last use of this reference in {s} on this path."),
        ]);
    }
}
