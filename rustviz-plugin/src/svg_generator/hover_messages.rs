
use crate::svg_generator::data::Function;

/* Event Dot messages: shows up when someone hovers over a dot */

/// Escape a name (`s`, `p.x`, or an operator such as `<` or `&`) for a
/// tooltip. A tooltip is HTML stored in an SVG attribute that is written
/// without escaping (the span markup around names is already in its
/// escaped form, `&lt;span …&gt;`), so a name needs two levels: `<`
/// becomes `&lt;` in the HTML, which is `&amp;lt;` in the attribute. A
/// bare `<` or `&` made the SVG invalid XML (#376).
///
/// bkfix3: spaces inside a string literal are part of its value (`"   "`
/// is three spaces), but the page shows the tooltip as HTML, which
/// collapses a run of spaces to one. Each space of such a run is written
/// as `&nbsp;` (escaped twice, as above), so the literal reads as written.
/// Spaces outside literals (an expression split over lines) still collapse.
pub fn escape_tooltip_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '&' => out.push_str("&amp;amp;"),
            '<' => out.push_str("&amp;lt;"),
            '>' => out.push_str("&amp;gt;"),
            '"' => {
                // (A char literal `'"'` opens no string.)
                let char_lit = !in_str && i > 0 && chars[i - 1] == '\'' && chars.get(i + 1) == Some(&'\'');
                if !char_lit { in_str = !in_str; }
                out.push_str("&amp;quot;");
            }
            '\\' if in_str => {
                out.push('\\');
                // (An escaped character, `\"`, doesn't end the literal.)
                if let Some(&next) = chars.get(i + 1) {
                    match next {
                        '"' => out.push_str("&amp;quot;"),
                        '&' => out.push_str("&amp;amp;"),
                        '<' => out.push_str("&amp;lt;"),
                        '>' => out.push_str("&amp;gt;"),
                        other => out.push(other),
                    }
                    i += 1;
                }
            }
            ' ' if in_str => {
                let run = chars[i..].iter().take_while(|&&c| c == ' ').count();
                if run > 1 {
                    for _ in 0..run { out.push_str("&amp;nbsp;"); }
                } else {
                    out.push(' ');
                }
                i += run;
                continue;
            }
            other => out.push(other),
        }
        i += 1;
    }
    out
}

/* The Event dot does not connect to any arrows, we typically follow the following format:
   ... happens
 */

// A drop of an `Rc` / `Arc` / `Weak` doesn't necessarily free the value
// it points to: it lowers a count, and only the last `Rc` / `Arc` frees
// the value (#373). Appended wherever a drop of such an owner is
// stated; empty for any other owner. RustViz doesn't count references,
// so it can't say whether this is the last one.

/* The Event dot is the source of an arrow, we typically follow the following format: 
   ... to <Resource Owner 1>
 */

/* The Event dot is the destination of an arrow, we typically follow the following format: 
   ... from <Resource Owner 1>
 */

pub(crate) fn function_logo_title(f: &Function) -> String {
    if f.inline_closure { return f.name.clone(); }
    // (D19/D52: a call the student didn't write by name, by its construct:
    // "The indexing `s[0..i]`". Only the single renderer names one so.)
    if let Some(phrase) = &f.operator_phrase {
        let styled: String = phrase.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect();
        let mut chars = styled.chars();
        return chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    }
    let name = styled_name_html(&f.name);
    if f.operator { format!("The {name} operator") } else { name }
}

// ─── Closure capture variants ────────────────────────────────────
//
// Used when the `to`/`is` of an event is a closure binding. Wording
// emphasizes that the move/borrow is happening because the closure
// captured the upvar, not because the user wrote an explicit `let
// y = x` / `let r = &x`.

/* Arrow messages: shows up when someone hovers over an arrow */

/* State messages: shows up on the vertical lines for every value/reference */

fn format_arm_path(labels: &str, name: impl Fn(&str) -> String, written: (&str, &str), case: (&str, &str), skipped: (&str, &str)) -> String {
    let mut out = String::new();
    for part in no_else_parts(labels) {
        let (first, next, body) = match part {
            PathPart::Written(segs) => (written.0, written.1, segs.iter().map(|s| name(s)).collect::<Vec<_>>().join(" / ")),
            // (A literal condition's path is said by what happens on it,
            // never "If the if body is skipped".)
            PathPart::Case(c) if c == crate::svg_generator::data::SKIPPED_BODY_CASE => (skipped.0, skipped.1, c),
            PathPart::Case(c) => (case.0, case.1, case_code(&c, &name)),
        };
        if out.is_empty() { out = first.replace("{}", &body); } else { out += &next.replace("{}", &body); }
    }
    out
}

/// D71.3: "On the X path" for an arm's label (`labels` joined by " / ",
/// each rendered by `name`), and for the path of an `if` with no `else`.
pub fn on_arm_path(labels: &str, name: impl Fn(&str) -> String) -> String {
    format_arm_path(labels, name, ("On the {} path", ", on the {} path"), ("If {}", ", if {}"), ("On the path where {}", ", on the path where {}"))
}

/// Code in a compiler-sourced condition label. The label stays plain in
/// the model so the contract reads the same expression as the sentence.
fn case_code(case: &str, name: &impl Fn(&str) -> String) -> String {
    case.split('`').enumerate().map(|(i, p)| if i % 2 == 1 { name(p) } else { p.to_owned() }).collect()
}

/// One run of a path's labels: written arm labels or the implicit-else
/// paths between them, said as a clause.
enum PathPart { Written(Vec<String>), Case(String) }

/// `labels` (joined by " / ") as runs of written labels and of
/// implicit-else labels (`data::no_else_case`). A run of several
/// implicit-else labels, nested `if`s without `else`, is one clause:
/// "both conditions are false", "neither pattern matches".
fn no_else_parts(labels: &str) -> Vec<PathPart> {
    use crate::svg_generator::data::{no_else_case, NO_ELSE_ARM, NO_ELSE_LET_ARM};
    fn case(run: &[&str]) -> String {
        if run.iter().any(|l| {
            l.starts_with("condition false: ")
                || l.starts_with("condition true: ")
                || *l == crate::svg_generator::data::LET_ELSE_MATCH_ARM
        }) {
            // (sp2: a run with a `let … else` whose pattern matches beside
            // other patterns, nested: each pattern by its place, outermost
            // first, "the first pattern doesn't match and the second
            // pattern matches".)
            let pattern = |l: &str| l == NO_ELSE_LET_ARM || l == crate::svg_generator::data::LET_ELSE_MATCH_ARM;
            let numbered = run.iter().filter(|l| pattern(l)).count() > 1;
            let ordinals = ["first", "second", "third", "fourth", "fifth"];
            let mut k = 0;
            return run.iter().filter_map(|l| {
                let case = no_else_case(l)?;
                if numbered && pattern(l) {
                    let ord = ordinals.get(k).copied();
                    k += 1;
                    if let Some(ord) = ord { return Some(case.replacen("the pattern", &format!("the {ord} pattern"), 1)); }
                }
                Some(case.to_owned())
            }).collect::<Vec<_>>().join(" and ");
        }
        let conds = run.iter().filter(|l| **l == NO_ELSE_ARM).count();
        let pats = run.iter().filter(|l| **l == NO_ELSE_LET_ARM).count();
        let cond = match conds { 0 => None, 1 => Some("the condition is false".to_owned()), 2 => Some("both conditions are false".to_owned()), n => Some(format!("all {n} conditions are false")) };
        let pat = match pats { 0 => None, 1 => Some("the pattern doesn't match".to_owned()), 2 => Some("neither pattern matches".to_owned()), _ => Some("none of the patterns match".to_owned()) };
        match (cond, pat) {
            (Some(c), Some(p)) => format!("{c} and {p}"),
            (Some(c), None) => c,
            (None, Some(p)) => p,
            (None, None) => no_else_case(run[0]).unwrap_or_default().to_owned(),
        }
    }
    let mut parts = Vec::new();
    // A division operator within the condition's code span is not a
    // separator between path components.
    let mut segs = Vec::new();
    let mut start = 0;
    let mut code = false;
    for (i, c) in labels.char_indices() {
        if c == '`' { code = !code; }
        if !code && labels[i..].starts_with(" / ") {
            segs.push(&labels[start..i]);
            start = i + 3;
        }
    }
    segs.push(&labels[start..]);
    let mut i = 0;
    while i < segs.len() {
        let implicit = no_else_case(segs[i]).is_some();
        let j = (i..segs.len()).find(|&j| no_else_case(segs[j]).is_some() != implicit).unwrap_or(segs.len());
        parts.push(if implicit { PathPart::Case(case(&segs[i..j])) } else { PathPart::Written(segs[i..j].iter().map(|s| (*s).to_owned()).collect()) });
        i = j;
    }
    parts
}

// FullPrivilege but the owner is a Copy type (i32 etc.), so the
// "owner of the resource" framing doesn't fit — primitives are
// values, not heap-backed resources. Used for the timeline-stripe
// tooltip and the vertical lifeline.
// A non-Copy owner with nothing to drop: also a value, not a resource (#484).
// The line of a struct some of whose fields were moved out (#1157):
// it can't be used as a whole any more, only the fields still in it.
// `maybe`: on some paths through a conditional above only; Rust still
// rejects using the struct as a whole after it.

/// The holder named, in `event_dot_reacquire_still_borrowed`, for a
/// borrow only a `for` loop's iterator holds (#900). Not a variable, so
/// not styled as one.
pub const LOOP_ITERATOR_HOLDER: &str = "the `for` loop's iterator";

// ── Conditional join-point messages ────────────────────────────────
//
// Tooltip on the per-variable merge dot at the bottom of an `if` /
// `match` / `if let`. Says what happened to the variable across the
// branches, so the reader doesn't have to scan each branch's history
// to figure out whether the resource is still owned. Wording follows
// Rust's actual rule: "moved in any branch above" → unusable here,
// no matter how many branches actually moved it. Resource ownership
// at the join is binary (owned vs. not), and the messaging tracks
// that, not the raw count.

// ── Maybe-initialized `let x;` locals (#244) ──────────────────────
//
// `let mut s; if c { s = String::from("a"); }`: after the `if`, s holds
// a value on the path that assigned it and none on the other. rustc
// rejects any read of s there (E0381, "possibly-uninitialized"), and
// keeps a runtime drop flag for it, like for a maybe-moved variable: s's
// next assignment, or else its scope end, drops the old value only if
// there is one. The wording mirrors the maybe-moved messages above.

// ── Temporaries a `let` extends through a branch (#1397) ─────────
//
// `let r = if c { &String::from("x") } else { &s };`: Rust extends the
// String temporary the if branch borrows to the end of the enclosing
// block (since 1.79), but only that path makes it, so a drop flag
// decides whether it is dropped there. Drawn like a `let x;` assigned in
// that branch only (#244). `made_at`: the line the branch makes it on.

// ── `let x;` locals assigned in a loop (#786) ─────────────────────
//
// `let mut s; for … { s = String::from("x"); }`: the first time round,
// the assignment initializes s; later times round, it first drops the
// String an earlier iteration assigned, if s still holds it. After the
// loop s holds a value only if the loop assigned it (a `while` / `for`
// may not run at all, a `break` may come first): rustc rejects a read
// there (E0381), and a drop flag decides what's dropped.

// Extra text for a column label: for a subscript (`s₂`), a variable
// that shadows an earlier one of the same name (`let s` while the first
// `s` is in scope, see `binding_name`); for a column of a variable whose
// same-named variables in separate scopes are a different kind of value
// and have columns of their own (#598), that it is a different variable
// from those. Empty for any other name.
pub fn shadowed_name_note(name: &String, note: Option<&crate::svg_generator::data::ShadowNote>) -> String {
    let Some(note) = note else { return String::new() };
    let mut out = String::new();
    // nfix1 (F2): declarations of differing mutability, each named.
    let mixed = mixed_mutability_words(&note.mutability);
    if let (Some((base, _)), Some(shadowed)) = (crate::expr_visitor_utils::split_numbered_name(name), &note.shadows) {
        let base = String::from(crate::expr_visitor_utils::written_name(base));
        let declared = match note.lines.as_slice() {
            _ if !mixed.is_empty() => format!(
                "a column for distinct variables named {}, declared {mixed} (in different branches or blocks, so only one exists at a time)",
                styled_name_html(&base)),
            [one] => format!("a new variable named {}, declared on line {}", styled_name_html(&base), one),
            many => {
                let (last, init) = many.split_last().unwrap();
                let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
                format!(
                    "a column for distinct variables named {}, declared on lines {} and {} (in different branches or blocks, so only one exists at a time)",
                    styled_name_html(&base), init.join(", "), last
                )
            }
        };
        out += &format!(". {0} shadows {1}: it is {2}", styled_name_html(name), styled_name_html(shadowed), declared);
    } else if !mixed.is_empty() {
        out += &format!(". Declared {mixed} (in different branches or blocks, so only one exists at a time)");
    }
    if let Some((last, init)) = note.apart_from.split_last() {
        // (txfix18 C026: each line is a declaration of its own variable,
        // `if let Some(z) = a` and `let z = 3`: "the z declared on lines 4
        // and 9" would make them one.)
        let (lines, which) = if init.is_empty() {
            (format!("line {}", last), "the")
        } else {
            let init: Vec<String> = init.iter().map(|l| l.to_string()).collect();
            (format!("lines {} and {}", init.join(", "), last), "each")
        };
        out += &format!(
            ". A different variable from {which} {0} declared on {1} (separate scopes, so only one exists at a time)",
            styled_name_html(name), lines
        );
    }
    out
}

/// nfix1 (F2): "immutable on line 5 and mutable on line 9", for a column
/// whose declarations differ in mutability (`ShadowNote::mutability`).
/// Empty when they don't.
pub fn mixed_mutability_words(declarations: &[(usize, bool)]) -> String {
    if !declarations.iter().any(|&(_, m)| m != declarations[0].1) { return String::new(); }
    let lines = |mutable: bool| -> Vec<String> {
        let mut ls: Vec<usize> = declarations.iter().filter(|&&(_, m)| m == mutable).map(|&(l, _)| l).collect();
        ls.sort_unstable();
        ls.dedup();
        ls.iter().map(|l| l.to_string()).collect()
    };
    let group = |mutable: bool| {
        let ls = lines(mutable);
        let word = if mutable { "mutable" } else { "immutable" };
        match ls.split_last() {
            Some((last, [])) => format!("{word} on line {last}"),
            Some((last, init)) => format!("{word} on lines {} and {last}", init.join(", ")),
            None => String::new(),
        }
    };
    let first_mutable = declarations.iter().min_by_key(|&&(l, _)| l).is_some_and(|&(_, m)| m);
    let (a, b) = (group(first_mutable), group(!first_mutable));
    let comma = if lines(first_mutable).len() > 1 { "," } else { "" };
    format!("{a}{comma} and {b}")
}

// ── A new reference assigned by a failing condition (#603) ─────────
//
// `if let Some(_n) = y && { r = &s; r.len() > 3 } { … } else { … }`:
// when the condition assigns `&s` to `r` and then turns out false, the
// else branch (or the path that skips the body, or a later arm after a
// failed guard) runs after that assignment; when it fails before it,
// `r` still points to `t`. Which one happened is decided at run time, so
// the borrow checker treats both `s` and `t` as borrowed while `r` is
// live there (an `ExternalEvent::OrAltBorrow` with `chain`). `sources`
// is [s, t]: the new lender, then the old one.

// ── Several `break`s that carry a value (#561) ─────────────────────
//
// `let r = loop { if c { break a; } else { break b; } };`: every
// `break` value is paired with `r` where the loop ends, but only the
// `break` that ended the loop ran. `brk` is that `break` as written
// (`break a`), `None` when it is too long to quote.

/* Arrow titles, and the other tooltip prose the renderers used to build
 * inline. The renderers (`data.rs`, `timeline_panel.rs`) choose
 * geometry; the words live here, so every message can be checked
 * against Rust's semantics in one file. */

// set style for code string
pub(crate) static SPAN_BEGIN : &'static str = "&lt;span style=&quot;font-family: 'Source Code Pro', Consolas, 'Ubuntu Mono', Menlo, 'DejaVu Sans Mono', monospace, monospace !important;&quot;&gt;";
pub(crate) static SPAN_END : &'static str = "&lt;/span&gt;";

/// A name in code font for a tooltip, escaped (see `escape_tooltip_name`).
/// Structured place/value phrases render via `PlacePhrase::to_html` instead.
pub fn styled_name_html(name: &str) -> String {
    code_html(name)
}

pub(crate) fn code_html(name: &str) -> String {
    SPAN_BEGIN.to_string() + &escape_tooltip_name(name) + SPAN_END
}

/* Approximation notes (`ApproxNote`): what a figure simplifies, added to
   the tooltip of a dot drawn on the construct anyway. Each is one
   sentence in parentheses that says what RustViz doesn't draw, never
   that what it draws is complete. */

#[cfg(test)]
mod implicit_else_path_tests {
    use super::{on_arm_path};
    use crate::svg_generator::data::{NO_ELSE_ARM, NO_ELSE_LET_ARM};

    fn n(s: &str) -> String { s.to_owned() }

}

#[cfg(test)]
mod escape_tests {
    use super::escape_tooltip_name;

    // bkfix3 (m_01): a run of spaces in a string literal survives HTML's
    // whitespace collapsing; spaces in code outside literals don't change.
    #[test]
    fn literal_space_runs_are_non_breaking() {
        let nb = "&amp;nbsp;";
        let q = "&amp;quot;";
        assert_eq!(escape_tooltip_name("\"   \""), format!("{q}{nb}{nb}{nb}{q}"));
        assert_eq!(escape_tooltip_name("\"a b\""), format!("{q}a b{q}"));
        assert_eq!(escape_tooltip_name("f(a,  b)"), "f(a,  b)");
        assert_eq!(escape_tooltip_name("\"x\\\"  y\""), format!("{q}x\\{q}{nb}{nb}y{q}"));
        assert_eq!(escape_tooltip_name("'\"'  == c"), format!("'{q}'  == c"));
        assert_eq!(escape_tooltip_name("a < b && c"), "a &amp;lt; b &amp;amp;&amp;amp; c");
    }
}
