//! What the caption of a timeline stroke forbids, against rustc.
//!
//! A stroke that says "you can't move s, change it or borrow it mutably"
//! makes three claims about every line it covers. Each one is compiled: the
//! access is written after the line, in a copy of the program of its own, and
//! rustc must reject that copy. A caption that forbids changing `s` and is
//! silent about reading it also tells the reader that reading is fine, so that
//! read must compile. Only the drawn text and the stroke's place in
//! the drawing are read. Nothing comes from the text's producer, its records
//! or its replay, so a mistake those share still shows here.
//!
//! A stroke that says "s is borrowed immutably through r" also names who holds
//! the borrow. That is compiled as a path of its own after the line: a
//! conflicting use of `s`, then a use of `r`, then nothing (`loop {}`), so
//! only `r` can make rustc refuse it.
//!
//! A sentence that forbids something and can't be read is a failure too
//! (`unread`): new wording must be added to `read`, or it would go untested.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access { Read, Move, Assign, BorrowMut }

/// Where a sentence says the access is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    /// Everywhere on the stroke.
    All,
    /// "While L5's borrow lasts": somewhere on the stroke.
    Some,
    /// "after push on L7": once that line has run.
    After(u32),
    /// A closure retains exclusive access up to the named conflict.
    /// Check its capture on the last stroke gap before that event.
    Before(u32),
    /// At the join of the branch containing the cited move.
    Join(u32),
}

/// Some captions restrict the single field of an enum variant, or the
/// pointee of the reference in that field. Borrowing the entire enum
/// tests a different place. Keep the variant until the probe is emitted.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Payload {
    constructor: String,
    pointee: bool,
}

impl Payload {
    fn subject(text: &str) -> Option<(&str, Self)> {
        let rest = text.strip_prefix("the ").or_else(|| text.strip_prefix("The "))?;
        let (place, name, pointee) = if let Some(part) = rest.strip_prefix("value inside ") {
            let (p, v) = part.rsplit_once("'s ")?;
            (p, v, false)
        } else {
            let part = rest.strip_prefix("value behind the ")?;
            // Brief normalises "borrow of" and "part of" together.
            let (v, p) = part.split_once(" part of ").or_else(|| part.split_once(" part "))?;
            (p, v, true)
        };
        is_ident(name).then(|| (place, Self { constructor: name.to_owned(), pointee }))
    }

    fn probe(&self, access: Access, place: &str) -> String {
        let constructor = &self.constructor;
        let via = if self.pointee { "&mut " } else { "" };
        let pat = match access {
            Access::Read => "ref __rv_part",
            Access::Move => "__rv_part",
            Access::Assign | Access::BorrowMut => "ref mut __rv_part",
        };
        let use_part = match access {
            Access::Assign => "*__rv_part = { fn rv_new<T>() -> T { loop {} } rv_new() };",
            _ => "let _ = __rv_part;",
        };
        format!("if let {constructor}({via}{pat}) = {place} {{ {use_part} }}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Denial { access: Access, place: String, reach: Reach, sentence: String,
    payload: Option<Payload>,
    /// The sentence allows the access instead, in words or by silence.
    allows: bool,
    /// The access is refused because this variable holds the borrow.
    holder: Option<String> }

/// What one caption forbids, the sentences left out (with why), and the ones
/// that can't be read.
#[derive(Debug, Default)]
struct Reading { denials: Vec<Denial>, left_out: Vec<&'static str>, unread: Vec<String> }

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|c| c.is_alphabetic() || c == '_') && c.all(|c| c.is_alphanumeric() || c == '_')
}

/// A place a probe can name: `s`, `p.x`, `t.0`, `*r`, `(*p).x`.
fn place(words: &str) -> Option<String> {
    let bare: String = words.chars().filter(|c| !matches!(c, '*' | '(' | ')')).collect();
    let mut parts = bare.split('.');
    (parts.next().is_some_and(is_ident)
        && parts.all(|p| is_ident(p) || (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))))
        .then(|| words.to_owned())
}

fn root(place: &str) -> &str {
    place.trim_start_matches(['*', '(']).split(['.', ')']).next().unwrap()
}

/// The words before the first of `ends`.
fn before<'a>(s: &'a str, ends: &[&str]) -> &'a str {
    &s[..ends.iter().filter_map(|e| s.find(e)).min().unwrap_or(s.len())]
}

/// "s is mutably borrowed through a and b", "a and b keep s mutably borrowed":
/// (s, is the borrow mutable, [a, b]). `None`: the sentence names no holder.
fn holders(s: &str) -> Option<Result<(String, bool, Vec<String>), ()>> {
    // What a later use would do is the denial it follows.
    if s.starts_with("That would keep") { return None }
    let s = s.split_once(", Rust keeps ").filter(|(a, _)| a.starts_with("Even after ")).map_or(s.to_owned(), |(_, r)| format!("Rust keeps {r}"));
    // The holder's own words come first in "While s is borrowed … through r, you can't …".
    let s = s.strip_prefix("While ").map_or(s.as_str(), |r| before(r, &[", you "]));
    let mutable = |t: &str| if t.contains("immutabl") || t.contains("read-only") { Some(false) } else if t.contains("mutabl") { Some(true) } else { None };
    let (lender, how, holder) = if let Some((l, h)) = s.split_once(" borrowed immutably through ").or_else(|| s.split_once(" is read-only while borrowed through ")) {
        (l.trim_end_matches(" is"), "immutable", h)
    } else if let Some((l, h)) = s.split_once(" is mutably borrowed through ") {
        (l, "mutable", h)
    } else if let Some((l, h)) = s.strip_prefix("Mutable borrow of ").and_then(|r| r.split_once(" through ")) {
        (l, "mutable", h)
    } else if let Some((l, h)) = s.strip_prefix("Rust keeps ").and_then(|r| r.split_once(" borrowed in case ")) {
        // (Either kind of borrow refuses a mutable one.)
        (l, "immutable", before(h, &[" drops"]))
    } else if let Some((h, l)) = s.split_once(" keeps ").or_else(|| s.split_once(" keep ").filter(|(_, l)| l.contains("borrow"))) {
        let (l, how) = if let Some(l) = l.strip_prefix("the mutable borrow of ") { (before(l, &[" active"]), "mutable") }
            else if let Some((l, _)) = l.split_once("'s mutable borrow active") { (l, "mutable") }
            else if let Some((l, _)) = l.split_once("'s immutable borrow active") { (l, "immutable") }
            else if let Some((l, how)) = [" immutably borrowed", " mutably borrowed"].iter().find_map(|k| l.split_once(k).map(|(l, _)| (l, *k))) { (l, how) }
            else { return Some(Err(())) };
        let h = if h == "Rust" { s.rsplit_once(" for ").map(|(_, h)| h.strip_prefix("uses of ").unwrap_or(h))? } else { h };
        (l, how, ["The immutable reference ", "The mutable reference ", "The reference ", "Using "].iter().find_map(|k| h.strip_prefix(k)).unwrap_or(h))
    } else {
        return None;
    };
    let holders: Vec<String> = before(holder, &[" from L", " here"]).replace(" and ", ", ").replace(" or ", ", ").split(", ").map(|h| h.trim().to_owned()).filter(|h| !h.is_empty()).collect();
    Some(match (mutable(how), holders.is_empty()) { (Some(m), false) => Ok((lender.to_owned(), m, holders)), _ => Err(()) })
}

/// The restriction is on the closure. "Through r" names what it captures,
/// not a route by which the student might try to use the closure.
fn second_closure(s: &str, var: &str) -> Option<(u32, String)> {
    let after = s.strip_prefix("You can't use ")?.strip_prefix(var)?.strip_prefix(" after L")?;
    let (line, lender) = after.split_once(", where another closure takes mutable access through ")?;
    Some((line.parse().ok()?, place(lender)?))
}

/// Check the use of the named closure after the conflict and, separately,
/// the named reference with the closure as its only later user. In the
/// two-sentence forms accept the explanation only beside its own denial.
fn closure_access(s: &str, previous: Option<&str>, var: &str, out: &mut Reading) -> bool {
    let held = |place, line| Denial {
        access: Access::Read, place, reach: Reach::Before(line), sentence: s.to_owned(),
        allows: false, holder: Some(var.to_owned()), payload: None,
    };
    if s == "Two closures can't share that access" {
        if previous.and_then(|p| second_closure(p, var)).is_none() {
            out.unread.push(s.to_owned());
        }
    } else if s.contains(", where another closure takes mutable access") {
        if let Some((line, lender)) = second_closure(s, var) {
            out.denials.push(Denial {
                access: Access::Read, place: var.to_owned(), reach: Reach::After(line), sentence: s.to_owned(),
                allows: false, holder: None, payload: None,
            });
            out.denials.push(held(lender, line));
        } else {
            out.unread.push(s.to_owned());
        }
    } else if let Some(rest) = s.strip_prefix("It keeps mutable access through ") {
        let lender = rest.strip_suffix("'s last use").and_then(|r| r.split_once(" until "))
            .filter(|(_, name)| *name == var).and_then(|(p, _)| place(p));
        let denied = out.denials.last().filter(|d| {
            Some(d.sentence.as_str()) == previous && d.place == var && d.access == Access::Read
                && d.holder.is_none() && !d.allows
        });
        if let (Some(p), Some(Reach::After(line))) = (lender, denied.map(|d| d.reach)) {
            out.denials.push(held(p, line));
        } else {
            out.unread.push(s.to_owned());
        }
    } else {
        return false;
    }
    true
}

/// The denials in `text`, the caption of a stroke of `var`.
fn read(text: &str, var: &str) -> Reading {
    let mut out = Reading::default();
    // "Can't write through it", "no writes through m": writes the target.
    let text = text.replace('’', "'").replace("write through", "change the same value through").replace("No writes through", "No change of the same value through");
    // The place the last "borrow of X" named: what "it" stands for.
    let mut borrowed: Option<String> = None;
    let mut counted_move = None;
    let mut last = None;
    for s in text.split_inclusive(". ").map(|s| s.trim().trim_end_matches('.')) {
        let previous = last.replace(s);
        if closure_access(s, previous, var, &mut out) { continue }
        if s.contains("never runs") && s.contains("move") {
            counted_move = s.split('L').skip(1).find_map(|tail| {
                let n = tail.bytes().take_while(u8::is_ascii_digit).count();
                tail[..n].parse::<u32>().ok()
            });
        }
        for lead in [" borrow of ", " borrows "] {
            if let Some((_, rest)) = s.split_once(lead) {
                let words = before(rest, &[" from L", " in ", " on L", " lasts", " for ", " as ", ",", " immutably", " mutably", " can "]);
                borrowed = Some(words.to_owned());
            }
        }
        // "It" can refer to a projection other than the column name.
        // In particular, using r and using *r need not have the same
        // answer while the pointee is lent.
        if let Some(noun) = s.strip_suffix(" is mutably borrowed")
            .or_else(|| s.strip_suffix(" is immutably borrowed"))
        {
            let subject = noun.strip_prefix("The String in ").unwrap_or(noun);
            borrowed = Some(subject.to_owned());
        }
        if s.contains("in scope") || s.contains("been created yet") { continue }
        match holders(s) {
            Some(Ok((lender, mutable, names))) => for holder in names {
                let (Some(place), Some(_)) = (place(&lender), place(&holder)) else { out.left_out.push("names no holder a probe can name"); continue };
                let access = if mutable { Access::Read } else { Access::BorrowMut };
                out.denials.push(Denial { access, place, reach: Reach::All, sentence: s.to_owned(), allows: false, holder: Some(holder), payload: None });
            },
            Some(Err(())) => out.unread.push(s.to_owned()),
            None => {}
        }
        let lower = s.to_lowercase();
        // A move on a branch which cannot execute can still affect use
        // after the branches meet. Check both halves of the claim.
        let split = s.strip_prefix("After the branches meet, you can read ")
            .and_then(|x| x.split_once(" but not all of "))
            .or_else(|| s.split_once(" stays readable, not all of "));
        if let Some((field, whole)) = split {
            let (Some(line), Some(field), Some(whole)) = (counted_move, place(field), place(whole)) else {
                out.unread.push(s.to_owned());
                continue;
            };
            for (place, allows) in [(field, true), (whole, false)] {
                out.denials.push(Denial { access: Access::Read, place, reach: Reach::Join(line),
                    sentence: s.to_owned(), allows, holder: None, payload: None });
            }
            continue;
        }
        // The reference a borrow went through, before what it forbids.
        let lent = s.split_once(" borrow through ").map(|(_, r)| before(r, &[", ", " lasts"]));
        let clause = if let Some(subject) = s.strip_suffix(" can't be used as a whole") {
            format!("use {subject}")
        } else if let Some(at) = ["can't ", "cannot ", "won't let you "].iter().filter_map(|k| s.find(k).map(|i| i + k.len())).min() {
            s[at..].to_owned()
        } else if let Some(at) = lower.find("no ").filter(|&i| var != "no" && (i == 0 || lower[..i].ends_with([' ', ',']))) {
            let rest = &s[at + 3..];
            if rest.starts_with("value") || rest.starts_with("drop") || rest.starts_with("path") {
                if !rest.starts_with("value") { continue }
                // "s has no value yet", "s may have no value here".
                let subject = before(s.rsplit(", ").next().unwrap(), &[" has no", " may have no"]);
                match place(subject) {
                    Some(place) if !out.denials.iter().any(|d| d.place == place && d.access == Access::Read && d.holder.is_none()) =>
                        out.denials.push(Denial { access: Access::Read, place, reach: Reach::All, sentence: s.to_owned(), allows: false, holder: None, payload: None }),
                    Some(_) => {}
                    None => out.left_out.push("names no place a probe can name"),
                }
                continue;
            }
            // "No whole use of p", "No read here", "No move, assignment or mutable borrow".
            rest.replace("further ", "").replace("whole use", "use").replace("direct use", "use").replace("direct access to", "use").replace("access through", "use through")
                .replace("assignment to", "assign to").replace("assignment", "assign to").replace("mutable borrow", "mutably borrow")
                .replace("borrow of the whole", "borrow the whole")
                .replace(" of ", " ").replace("reborrow", "borrow")
        } else if matches!(s, "Read only until the call starts" | "Read only here") {
            let subject = borrowed.as_deref().unwrap_or(var);
            format!("assign to {subject} or mutably borrow {subject}")
        } else if s.contains("read-only") || s.contains("ead-only") {
            // "s is read-only while borrowed through r", "Read-only here".
            let subject = before(s, &[" is read-only"]);
            let subject = if subject == s { var } else { subject };
            format!("assign to {subject} or mutably borrow {subject}")
        } else if s.contains("n't ") || lower.contains(" not ") {
            // A statement about something else ("isn't used again").
            if ["can", "may not", "must not"].iter().any(|k| lower.contains(&format!("{k}n't")) || lower.contains(&format!("{k} "))) {
                out.unread.push(s.to_owned());
            }
            continue;
        } else {
            continue;
        };
        if ["guard", "at the join", "after the join", "after the loop", "this branch starts", "on entry", " then", "block's exit",
            "until reassignment", "until this assignment"].iter().any(|k| lower.contains(k)) {
            out.left_out.push("about a point the stroke only leads to");
            continue;
        }
        let through = clause.split_once(" through ").or_else(|| clause.split_once(" using ")).map(|(_, r)| before(r, &[" ", ","]).to_owned());
        // "Through the original reference", "through it", "through the m reference".
        let through = through.map(|t| match t.as_str() {
            "the" | "it" => lent.or_else(|| s.split_once("read through ").map(|(_, r)| before(r, &[" ", ","]))).unwrap_or(var).to_owned(),
            _ => t,
        });
        let reach = if lower.contains("after the branches meet") {
            let Some(line) = counted_move else {
                out.unread.push(s.to_owned());
                continue;
            };
            Reach::Join(line)
        } else if let Some((_, rest)) = clause.split_once(" after ") {
            match rest.rsplit_once(" on L").and_then(|(_, n)| n.parse().ok()) {
                Some(line) => Reach::After(line),
                None => Reach::All,
            }
        } else if ["while ", "during ", "until it ends", "until that borrow ends", "can reach here"].iter().any(|k| lower.contains(k)) {
            Reach::Some
        } else {
            Reach::All
        };
        let list = before(&clause, &[", but ", " until ", " while ", " during ", " after ", " here", " outside ", " through ", " using ", " before "]);
        // "move, reassign or mutably borrow s": a verb without its own object
        // takes the next one's.
        let mut verbs: Vec<(Access, String)> = Vec::new();
        let mut bad = false;
        for item in list.replace(" or ", ", ").replace(" and ", ", ").split(", ").map(str::trim).filter(|i| !i.is_empty()) {
            let (access, object) = [
                ("mutably borrow", Access::BorrowMut), ("assign to", Access::Assign), ("replace", Access::Assign), ("reassign", Access::Assign), ("change", Access::Assign),
                ("move", Access::Move), ("borrow", Access::BorrowMut), ("read", Access::Read), ("use", Access::Read), ("access", Access::Read),
                ("copy", Access::Read), ("call", Access::Read),
            ].into_iter().find_map(|(v, a)| {
                let rest = item.strip_prefix(v)?;
                (rest.is_empty() || rest.starts_with(' ')).then(|| (a, rest.trim()))
            }).unwrap_or_else(|| { bad = true; (Access::Read, item) });
            let object = object.strip_suffix(" mutably").unwrap_or(object);
            let object = object.strip_suffix(" as a whole").unwrap_or(object);
            let object = object.strip_suffix(" directly").unwrap_or(object);
            // A borrow of its String borrows the whole of `s`.
            let object = object.strip_prefix("the String in ").unwrap_or(object);
            let object = object.strip_prefix("all of ").or_else(|| object.strip_prefix("the whole ")).unwrap_or(object);
            let object = object.strip_suffix(" again").unwrap_or(object);
            let object = if object == "this binding" || object == "again" || object == "directly" || object == "as a whole" || object == "mutably" { "" } else { object };
            verbs.push((access, object.to_owned()));
        }
        if bad || verbs.is_empty() {
            out.unread.push(s.to_owned());
            continue;
        }
        let mut next = String::new();
        for (_, object) in verbs.iter_mut().rev() {
            if object.is_empty() { object.clone_from(&next) } else { next.clone_from(object) }
        }
        for (access, object) in verbs {
            let named = match object.as_str() {
                "" => through.clone().map_or(var.to_owned(), |t| format!("*{t}")),
                "it" if through.is_none() => borrowed.clone().unwrap_or_else(|| var.to_owned()),
                "through it" => continue,
                // On the column of a field (`self.b`) that field, else the target.
                "the same value" | "the borrowed value" => match through.as_deref().unwrap_or(var) {
                    t if var.split_once('.').is_some_and(|(r, _)| r == t) => var.to_owned(),
                    t => format!("*{t}"),
                },
                o => o.to_owned(),
            };
            let (subject, payload) = Payload::subject(&named)
                .map_or((named.as_str(), None), |(s, target)| (s, Some(target)));
            let Some(place) = place(subject) else {
                out.left_out.push("names no place a probe can name");
                continue;
            };
            if through.as_deref().is_some_and(|t| root(t) != root(&place)) {
                out.left_out.push("reached through another reference");
                continue;
            }
            out.denials.push(Denial { access, place, reach, sentence: s.to_owned(), allows: false, holder: None, payload });
        }
    }
    // Forbids writing `x` and not reading it: reading is fine.
    for d in out.denials.clone() {
        if d.holder.is_none() && d.access != Access::Read && !out.denials.iter().any(|x| x.access == Access::Read && x.place == d.place && x.payload == d.payload && x.holder.is_none()) {
            out.denials.push(Denial { access: Access::Read, reach: Reach::All, allows: true, ..d });
        }
    }
    out.denials.sort();
    out.denials.dedup();
    out
}

/// What rustc says about one probe.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Verdict {
    /// The access is refused. Not `here`: it makes another line fail, such as
    /// the use of a reference, which keeps its borrow alive.
    Refused { here: bool },
    Compiles,
    Undecided(&'static str),
}

/// Codes that say an access itself is refused, whatever the binding's `mut`.
fn refuses(access: Access, code: &str) -> bool {
    CONFLICT.contains(&code) || matches!(code, "E0507" | "E0508" | "E0509" | "E0597" | "E0515" | "E0521" | "E0716" | "E0713" | "E0626")
        // A moved value used later is E0382 whether or not it was borrowed.
        || (NO_VALUE.contains(&code) && access != Access::Move)
}

/// Compiles every probe, each in its own copy of the program (a module), so no
/// probe can cause or hide an error of another. (line, column to insert at,
/// access, place, the borrow's holder, optional single-field variant)
type Edit = (u32, Option<ArmEntry>, Access, String, Option<String>, Option<Payload>);

fn verdicts(src: &str, edits: &[Edit]) -> Result<Vec<Verdict>, String> {
    let mut out = vec![Verdict::Undecided("the probe doesn't type-check there"); edits.len()];
    // An inner attribute or a crate path means something else in a module.
    let apart = ["#![", "crate::", "super::", "macro_rules!", "extern crate", "#[no_mangle]", "#[unsafe(no_mangle)]"].iter().any(|k| src.contains(k));
    let per_run = if apart { 1 } else { (6000 / (src.lines().count() + 4)).clamp(1, 100) };
    for chunk in (0..edits.len()).collect::<Vec<_>>().chunks(per_run) {
        let mut active = chunk.to_vec();
        // A probe that doesn't type-check keeps rustc from checking borrows at
        // all, so those are dropped and the rest compiled again.
        for round in 0.. {
            if active.is_empty() { break }
            if round == 8 { return Err("probes still don't type-check after 8 rounds".into()) }
            let mut text = String::new();
            let mut ends: Vec<u32> = Vec::new();
            let mut probe_at = HashMap::new();
            for &k in &active {
                let (line, entry, access, place, holder, payload) = &edits[k];
                let edit = if let Some(target) = payload {
                    target.probe(*access, place)
                } else { match access {
                    Access::Read => format!("let _ = &{place};"),
                    Access::Move => format!("let _rv_moved = {place};"),
                    Access::Assign => format!("{place} = {{ fn rv_new<T>() -> T {{ loop {{}} }} rv_new() }};"),
                    Access::BorrowMut => format!("let _ = &mut {place};"),
                }};
                let edit = holder.as_ref().map_or(edit.clone(), |h|
                    format!("if {{ fn rv_any() -> bool {{ loop {{}} }} rv_any() }} {{ {edit} let _ = &{h}; loop {{}} }}"));
                let mut ins = entry_wrappers(entry.iter().copied());
                let (l, col) = entry.map_or((*line, None), |e| (e.at.0, Some(e.at.1)));
                let id = ins.len();
                ins.push((l, col, edit));
                let (body, lines) = insert_lines(src, &ins);
                let start = ends.last().copied().unwrap_or(0) + u32::from(!apart);
                probe_at.insert(k, start + lines.into_iter().find_map(|(n, j)| (j == id).then_some(n)).expect("the probe's line"));
                if apart { text.push_str(&body) } else { text.push_str(&format!("mod rv_probe_{k} {{\n{body}}}\n")) }
                ends.push(text.lines().count() as u32);
            }
            let mut said: HashMap<usize, Vec<(Option<String>, bool)>> = HashMap::new();
            for (code, line, msg, _) in rustc_errors(&text)? {
                let Some(line) = line else { return Err(format!("probe program failed: {msg}")) };
                let copy = ends.partition_point(|&e| e < line);
                let Some(&k) = active.get(copy) else { return Err(format!("probe program failed at line {line}: {msg}")) };
                said.entry(k).or_default().push((code, probe_at[&k] == line));
            }
            // (No code: "lifetime may not live long enough", also from borrowck.)
            let borrowck = |c: &Option<String>| c.as_deref().is_none_or(|c| refuses(Access::Read, c) || matches!(c, "E0384" | "E0594" | "E0596" | "E0373" | "E0499"));
            let (untyped, typed): (Vec<usize>, Vec<usize>) = active.iter().partition(|k| said.get(k).is_some_and(|e| e.iter().any(|(c, _)| !borrowck(c))));
            if !untyped.is_empty() { active = typed; continue }
            for k in typed {
                let (access, held) = (edits[k].2, edits[k].4.is_some());
                out[k] = match said.get(&k) {
                    None => Verdict::Compiles,
                    // The holder's use must be what is refused with, here: a
                    // moved holder, or one whose borrow was over, holds nothing.
                    Some(e) if held => {
                        let conflict = |c: &Option<String>| c.as_deref().is_some_and(|c| CONFLICT.contains(&c));
                        if e.iter().any(|(c, here)| *here && conflict(c)) && e.iter().all(|x| x.1) { Verdict::Refused { here: true } } else { Verdict::Compiles }
                    }
                    Some(e) => match e.iter().filter(|(c, _)| c.as_deref().is_none_or(|c| refuses(access, c))).map(|x| x.1).max() {
                        Some(here) => Verdict::Refused { here },
                        None if e.iter().any(|(c, _)| c.as_deref() == Some("E0382")) => Verdict::Undecided("refused only because the value is used later"),
                        None => Verdict::Undecided("refused because the binding isn't `mut`"),
                    },
                };
            }
            break;
        }
    }
    Ok(out)
}

/// The lines on which the first block of an `if` opens.
#[derive(Default)]
struct SourceSites {
    thens: HashSet<u32>,
    branches: Vec<(u32, u32)>,
    variants: HashMap<String, BTreeSet<String>>,
}

impl<'ast> Visit<'ast> for SourceSites {
    // Use the written pattern path, including its module or enum.
    // Rustc still has to resolve it on the actual subject at the gap.
    fn visit_pat_tuple_struct(&mut self, p: &'ast syn::PatTupleStruct) {
        if p.qself.is_none() && p.elems.len() == 1 && !matches!(p.elems[0], syn::Pat::Rest(_))
            && p.path.segments.iter().all(|s| s.arguments.is_empty())
        {
            let mut path = p.path.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::");
            if p.path.leading_colon.is_some() { path.insert_str(0, "::"); }
            if let Some(last) = p.path.segments.last() {
                self.variants.entry(last.ident.to_string()).or_default().insert(path);
            }
        }
        visit::visit_pat_tuple_struct(self, p);
    }
    fn visit_expr_if(&mut self, e: &'ast syn::ExprIf) {
        self.thens.insert(e.then_branch.brace_token.span.open().start().line as u32);
        self.branches.push((e.if_token.span.start().line as u32, e.span().end().line as u32));
        visit::visit_expr_if(self, e);
    }
    fn visit_expr_match(&mut self, e: &'ast syn::ExprMatch) {
        self.branches.push((e.match_token.span.start().line as u32, e.span().end().line as u32));
        visit::visit_expr_match(self,e);
    }
}

/// The strokes of one program whose captions forbid an access rustc allows.
pub fn check(src: &str, timeline: &str, code: &str) -> (Vec<Violation>, Stats) {
    let mut st = Stats { programs: 1, ..Default::default() };
    let mut out = Vec::new();
    let skip = |st: &mut Stats, why| *st.skips.entry(why).or_default() += 1;
    if has_marker(src) { skip(&mut st, "program: rustviz: hide/skip"); return (out, st) }
    if let Some(why) = unprobeable_program(src) { skip(&mut st, why); return (out, st) }
    let mut d = match drawing(timeline, code) {
        Ok(d) => d,
        Err(e) => { out.push(infra(format!("couldn't read the panels: {e}"))); return (out, st) }
    };
    let Ok(file) = syn::parse_file(src) else { skip(&mut st, "program: syn can't parse it"); return (out, st) };
    match rustc_errors(src) {
        Ok(e) if e.is_empty() => {}
        Ok(_) => { skip(&mut st, "program: doesn't compile as an edition-2024 lib"); return (out, st) }
        Err(e) => { out.push(infra(e)); return (out, st) }
    }
    let mut pts = Points { src: src.lines().map(str::to_owned).collect(), ..Default::default() };
    pts.visit_file(&file);
    let mut syntax = SourceSites::default();
    syntax.visit_file(&file);
    let entries = std::mem::take(&mut pts.entries);
    pts.points.extend(entries.into_iter().map(|p| Point { then: syntax.thens.contains(&p.line), ..p }));

    // The gaps between lines each stroke is drawn over, from its place in the
    // drawing alone (`claims`, given numbers for captions).
    let captions: Vec<_> = d.segs.iter().map(|s| [s.tip.clone(), s.brief.clone()]).collect();
    d.refs.clear();
    for (i, s) in d.segs.iter_mut().enumerate() { s.tip = format!("segment {i}") }
    let mut geometry = Skips::new();
    let mut gaps: BTreeMap<usize, Vec<Claim>> = BTreeMap::new();
    // (Nothing happens between two rows, so a stretch at a fork that covers
    // only part of the gap speaks of the same point.)
    for down in [0.2, 0.5, 0.8] {
        for c in claims_at(&pts, &d, &mut geometry, down) {
            if let Some(i) = c.tip.strip_prefix("segment ").and_then(|s| s.parse().ok()) { gaps.entry(i).or_default().push(c) }
        }
    }

    // One stroke can be several shapes (two sides, a bend, a stretch above and
    // below a dot): the same column, lines (`s@L4-6`) and caption.
    let mark = |i: usize| -> String {
        let s = &d.segs[i];
        format!("{}{}", s.id.split_once(':').map_or(s.id.as_str(), |x| x.0), if s.leg.is_empty() { String::new() } else { format!(" on path {}", s.leg) })
    };
    let mut strokes: BTreeMap<(String, String), (usize, Vec<Claim>)> = BTreeMap::new();
    for (i, [text, brief]) in captions.iter().enumerate() {
        for t in [text, brief] {
            if t.is_empty() { continue }
            let s = strokes.entry((mark(i), t.clone())).or_insert_with(|| (i, Vec::new()));
            for c in gaps.get(&i).into_iter().flatten() {
                if !s.1.iter().any(|x| (x.line, x.entry) == (c.line, c.entry)) { s.1.push(c.clone()) }
            }
        }
    }
    struct Test { mark: String, var: String, denial: Denial, sites: Vec<usize> }
    let mut edits: Vec<Edit> = Vec::new();
    let mut index: HashMap<Edit, usize> = HashMap::new();
    let mut funcs = Vec::new();
    let mut tests = Vec::new();
    for ((mark, text), (i, gaps)) in &strokes {
        let var = &d.segs[*i].var;
        if d.segs[*i].state.ends_with("_gray") { continue }
        let reading = read(text, var);
        for s in reading.unread {
            out.push(Violation { check: "denial-unread", line: 0, var: var.clone(), text: format!("{mark}: can't read what this forbids: {s:?}") });
        }
        for why in reading.left_out { st.claims += 1; skip(&mut st, why) }
        for denial in reading.denials {
            st.claims += 1;
            let Some(first) = gaps.first() else {
                if std::env::var_os("RV_ORACLE_VERBOSE").is_some() { eprintln!("NOGAP\t{:?}\t{mark}\t{}\t{:?}\t{}", src.lines().find(|l| l.contains("let ")), d.segs[*i].state, d.segs[*i].lines.iter().map(|l| (l.1, l.3)).collect::<Vec<_>>(), denial.sentence) }
                // (A bend at a fork or a join: no line of source is there.)
                let rows: Vec<f64> = d.row.values().copied().collect();
                let whole = d.segs[*i].lines.iter().any(|&(_, a, _, b)| rows.iter().filter(|&&y| a.min(b) - 1.0 <= y && y <= a.max(b) + 1.0).count() > 1);
                skip(&mut st, if whole { "no statement ends on the stroke, on a known path" } else { "a stretch shorter than a line" });
                continue
            };
            let func = first.func;
            let name = root(&denial.place);
            if [Some(name), denial.holder.as_deref().map(root)].into_iter().flatten().any(|n| pts.items.contains(n) || pts.bindings[func].get(n) != Some(&1)) { skip(&mut st, "not a name bound once in the function"); continue }
            let mut payload = denial.payload.clone();
            if let Some(target) = &mut payload {
                let Some(paths) = syntax.variants.get(&target.constructor).filter(|v| v.len() == 1) else {
                    skip(&mut st, "no unique single-field variant pattern");
                    continue;
                };
                target.constructor.clone_from(paths.first().unwrap());
            }
            let at: Vec<(u32, Option<ArmEntry>)> = match denial.reach {
                Reach::Join(line) => {
                    // Locate the closing brace from the student's syntax.
                    // Probe the actual join even if this piece of a split
                    // line covers only the dead arm, and all later gaps.
                    let Some(end) = syntax.branches.iter().filter(|&&(a,z)| a <= line && line <= z)
                        .min_by_key(|&&(a,z)| z - a).map(|&(_,z)|z) else {
                        out.push(infra(format!("no branch for L{line} in {mark}")));
                        continue;
                    };
                    std::iter::once((end, None)).chain(gaps.iter().filter(|c|c.line >= end)
                        .map(|c|(c.line,c.entry))).collect()
                }
                Reach::After(line) => pts.points.iter().filter(|p| p.func == func && p.line >= line).map(|p| p.line).min().map(|l| (l, None)).into_iter().collect(),
                Reach::Before(line) => gaps.iter().filter(|p| p.line < line)
                    .max_by_key(|p| p.line).map(|p| (p.line, p.entry)).into_iter().collect(),
                _ => gaps.iter().map(|c| (c.line, c.entry)).collect(),
            };
            let sites = at.into_iter().map(|(line, entry)| {
                let e = (line, entry, denial.access, denial.place.clone(), denial.holder.clone(), payload.clone());
                *index.entry(e.clone()).or_insert_with(|| { edits.push(e); funcs.push(func); edits.len() - 1 })
            }).collect();
            tests.push(Test { mark: mark.clone(), var: var.clone(), denial, sites });
        }
    }
    let places: BTreeSet<ClaimSite> = edits.iter().zip(&funcs).map(|(e, &f)| (f, e.0, e.1)).collect();
    let live = match reachable(src, &pts, &places) {
        Ok(l) => l,
        Err(e) => { out.push(infra(e)); return (out, st) }
    };
    let ran: Vec<usize> = (0..edits.len()).filter(|&k| live.contains(&(funcs[k], edits[k].0, edits[k].1))).collect();
    let mut verdict = vec![Verdict::Undecided("dead code there"); edits.len()];
    match verdicts(src, &ran.iter().map(|&k| edits[k].clone()).collect::<Vec<_>>()) {
        Ok(v) => for (k, v) in ran.into_iter().zip(v) { verdict[k] = v },
        Err(e) => { out.push(infra(e)); return (out, st) }
    }
    let mut seen = BTreeSet::new();
    for t in tests {
        let allowed: Vec<u32> = t.sites.iter().filter(|&&k| verdict[k] == Verdict::Compiles).map(|&k| edits[k].0).collect();
        let refused: Vec<u32> = t.sites.iter().filter(|&&k| matches!(verdict[k], Verdict::Refused { here } if here || !t.denial.allows)).map(|&k| edits[k].0).collect();
        if allowed.is_empty() && refused.is_empty() {
            let why = t.sites.iter().find_map(|&k| match verdict[k] { Verdict::Undecided(w) => Some(w), Verdict::Refused { .. } => Some("the read makes another line fail (keeps a borrow alive)"), _ => None }).unwrap_or("no statement ends after that line");
            skip(&mut st, why);
            continue;
        }
        st.tested += 1;
        st.holders += usize::from(t.denial.holder.is_some());
        let (at, other) = if t.denial.allows { (refused, allowed) } else { (allowed, refused) };
        let wrong = if t.denial.reach == Reach::Some { other.is_empty() } else { !at.is_empty() };
        if wrong && seen.insert((t.mark.clone(), t.denial.access, t.denial.place.clone(), t.denial.holder.clone(), t.denial.payload.clone(), at.clone())) {
            st.violations += 1;
            if let Some(h) = &t.denial.holder {
                out.push(Violation { check: "holder", line: at[0], var: t.var, text: format!(
                    "{}: {:?}, but after {} rustc accepts a conflicting use of `{}` with only `{h}` used later", t.mark, t.denial.sentence,
                    at.iter().map(|l| format!("L{l}")).collect::<Vec<_>>().join(" "), t.denial.place) });
                continue;
            }
            out.push(Violation {
                check: if t.denial.allows { "denial-too-little" } else { "denial" },
                line: at[0],
                var: t.var,
                text: format!("{}: {:?} {} {:?} of `{}`, but rustc {} it after {}{}", t.mark, t.denial.sentence,
                    if t.denial.allows { "doesn't forbid" } else { "forbids" }, t.denial.access, t.denial.place,
                    if t.denial.allows { "refuses" } else { "accepts" },
                    at.iter().map(|l| format!("L{l}")).collect::<Vec<_>>().join(" "),
                    if other.is_empty() { String::new() } else { format!(" (as said after {} other lines of the stroke)", other.len()) }),
            });
        }
    }
    (out, st)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(text: &str) -> Vec<(Access, String, Reach)> {
        let r = read(text, "v");
        assert!(r.unread.is_empty(), "{text}: {:?}", r.unread);
        r.denials.into_iter().filter(|d| !d.allows && d.holder.is_none()).map(|d| (d.access, d.place, d.reach)).collect()
    }

    #[test]
    fn diagnostics_belong_to_the_module_that_called_the_macro() {
        // Extending r's use across assert_eq! is E0502. A diagnostic for
        // the implicit & on the left is allowed to originate in core.
        let source = "fn use_it() {\n    let mut value = 0;\n    let r = &mut value;\n    *r += 1;\n    assert_eq!(value, 1);\n}\n";
        // Let a definition line in a short macro file fall in the first
        // copy's numerical range. Charging an error from the second copy
        // to the first could make a false denial pass.
        let source = format!("{source}{}", "\n".repeat(80));
        let read = |line| (line, None, Access::Read, "r".to_string(), None, None);
        let before = read(4);
        let after = read(5);
        let refused = Verdict::Refused { here: false };
        assert_eq!(verdicts(&source, &[before.clone(), after.clone()]).unwrap(), [Verdict::Compiles, refused.clone()]);
        assert_eq!(verdicts(&source, &[after, before]).unwrap(), [refused, Verdict::Compiles]);
    }

    #[test]
    fn an_error_inside_nested_macros_points_to_the_outer_call() {
        let src = concat!(
            "macro_rules! inner { ($v:expr) => { assert_eq!($v, 1) } }\n",
            "macro_rules! outer { ($v:expr) => { inner!($v) } }\n",
            "fn use_it() {\n",
            "    let mut value = 0;\n",
            "    let r = &mut value;\n",
            "    *r += 1;\n",
            "    outer!(value);\n",
            "    let _ = &r;\n",
            "}\n",
        );
        let diags = rustc_errors(src).unwrap();
        assert!(diags.iter().any(|(c, l, _, _)| c.as_deref() == Some("E0502") && *l == Some(7)), "{diags:?}");
    }

    #[test]
    fn a_closure_denial_names_the_lender_and_the_later_use() {
        for (var, row, words) in [
            ("f", 19, "You can’t use f after L19, where another closure takes mutable access through r. Two closures can’t share that access."),
            ("f", 19, "You can’t use f after L19, where another closure takes mutable access through r."),
            ("add_bang", 10, "You can’t use add_bang after println! on L10. It keeps mutable access through r until add_bang’s last use."),
        ] {
            let parsed = read(words, var);
            assert!(parsed.left_out.is_empty() && parsed.unread.is_empty(), "{parsed:?}");
            assert!(parsed.denials.iter().any(|d| d.holder.is_none() && d.access == Access::Read
                && d.reach == Reach::After(row) && d.place == var && !d.allows), "{parsed:?}");
            assert!(parsed.denials.iter().any(|d| d.holder.as_deref() == Some(var) && d.place == "r"
                && d.access == Access::Read && !d.allows), "{parsed:?}");
        }
        for bad in [
            "Two closures can’t share that access.",
            "You can’t use f after L19. Two closures can’t share that access.",
            "You can’t use f after L19, where another closure takes mutable access through r. Two closures can’t share any access.",
            "It keeps mutable access through r until f’s last use.",
            "You can’t use f after println! on L10. It keeps mutable access through r until g’s last use.",
        ] {
            assert!(!read(bad, "f").unread.is_empty(), "{bad}");
        }
    }

    #[test]
    fn named_payloads_are_probed_on_their_own() {
        for words in [
            "The value inside *slot’s Some is mutably borrowed. You can’t use it directly here.",
            "No direct access to the value inside *slot’s Some.",
        ] {
            assert_eq!(says(words), vec![(Access::Read, "*slot".to_owned(), Reach::All)]);
        }
        for words in [
            "The value behind the Some part of s.v is immutably borrowed. You can’t change it or borrow it mutably here.",
            "No change or mutable borrow of the value behind the Some part of s.v.",
        ] {
            let r = read(words, "s");
            assert!(r.unread.is_empty() && r.left_out.is_empty(), "{r:?}");
            assert_eq!(r.denials.len(), 3);
            for (access, allows) in [(Access::Read, true), (Access::Assign, false), (Access::BorrowMut, false)] {
                assert!(r.denials.iter().any(|d| d.place == "s.v" && d.access == access && d.allows == allows));
            }
        }
    }

    #[test]
    fn holder_sentences_are_read() {
        let of = |t: &str| holders(t).map(|h| h.map(|(l, m, h)| (l, m, h.join("+"))));
        let is = |l: &str, m, h: &str| Some(Ok((l.to_owned(), m, h.to_owned())));
        assert_eq!(of("s is borrowed immutably through r"), is("s", false, "r"));
        assert_eq!(of("s is read-only while borrowed through r and q"), is("s", false, "r+q"));
        assert_eq!(of("s is mutably borrowed through it"), is("s", true, "it"));
        assert_eq!(of("Mutable borrow of *m through r"), is("*m", true, "r"));
        assert_eq!(of("a and b keep s immutably borrowed"), is("s", false, "a+b"));
        assert_eq!(of("Rust keeps v mutably borrowed for uses of o"), is("v", true, "o"));
        assert_eq!(of("Even after the write to h.r, Rust keeps s immutably borrowed for h"), is("s", false, "h"));
        assert_eq!(of("The immutable reference r keeps the mutable borrow of t active"), is("t", true, "r"));
        assert_eq!(of("Using x keeps ps's mutable borrow active"), is("ps", true, "x"));
        assert_eq!(of("While s is borrowed immutably through r, you can't move s as a whole"), is("s", false, "r"));
        assert_eq!(of("Rust keeps text borrowed in case guard drops during unwinding"), is("text", false, "guard"));
        // `keep` is a variable.
        assert_eq!(of("s owns its String until the move into keep on L9"), None);
        assert_eq!(of("While the immutable borrow of f in keep from L4 lasts, you can't assign to f"), None);
        assert_eq!(of("That would keep s mutably borrowed"), None);
        assert_eq!(of("s owns its String"), None);
    }

    #[test]
    fn denial_sentences_are_read() {
        use Access::*;
        use Reach::*;
        let at = |p: &str, r: Reach, a: &[Access]| a.iter().map(|&a| (a, p.to_owned(), r)).collect::<Vec<_>>();
        assert_eq!(says("s is borrowed immutably through r. You can read s, but can’t move it, assign to it or borrow it mutably."), at("v", All, &[Move, Assign, BorrowMut]));
        assert_eq!(says("While the immutable borrow of s in r from L5 lasts, you can’t move s, change it or borrow it mutably."), at("s", Some, &[Move, Assign, BorrowMut]));
        assert_eq!(says("You can read s, but can’t move, reassign or mutably borrow it."), at("v", All, &[Move, Assign, BorrowMut]));
        assert_eq!(says("p.0 was moved out, so you can’t use p as a whole."), at("p", All, &[Read]));
        assert_eq!(says("You can’t use s after push on L7. That would keep s borrowed."), at("s", After(7), &[Read]));
        assert_eq!(says("While the mutable reborrow lasts, you can’t use *r through r."), at("*r", Some, &[Read]));
        assert_eq!(says("s has no value yet."), at("s", All, &[Read]));
        assert_eq!(says("No whole use of p."), at("p", All, &[Read]));
        assert_eq!(says("No move, assignment or mutable borrow."), at("v", All, &[Move, Assign, BorrowMut]));
        assert_eq!(says("s is read-only while borrowed through r."), at("s", Some, &[Assign, BorrowMut]));
        assert_eq!(says("s isn’t in scope until its let ends."), []);
        // Silence about reading allows it; "can't use" doesn't.
        let allows = |t| read(t, "v").denials.iter().any(|d| d.allows && d.access == Read);
        assert!(allows("While it lasts, you can’t move it, change it or borrow it mutably."));
        assert!(!allows("While it lasts, you can’t use it directly."));
        assert_eq!(says("You can read through m, but can’t write through it."), at("*m", All, &[Assign]));
        assert_eq!(says("No writes through m while it lasts."), at("*m", Some, &[Assign]));
        assert_eq!(says("During L5’s mutable borrow through m, you can’t access the same value through the original reference."), at("*m", Some, &[Read]));
        assert_eq!(read("During L8’s immutable borrow through self, you can’t change the same value through the original reference.", "self.b").denials[0].place, "self.b");
        assert_eq!(says("No further read of this binding."), at("v", All, &[Read]));
        assert_eq!(says("*r is mutably borrowed. You can’t use it directly here."), at("*r", All, &[Read]));
        assert_eq!(says("No direct access to **p."), at("**p", All, &[Read]));
        assert_eq!(says("pair.0 can’t be used as a whole."), at("pair.0", All, &[Read]));
        assert_eq!(says("Rust counts L3’s move of de.a even though that line never runs. After the branches meet, you can read de.b but not all of de."), at("de", Join(3), &[Read]));
        assert_eq!(says("The move of de.a on L3 never runs but counts. After the branches meet, you can’t read de.a."), at("de.a", Join(3), &[Read]));
        assert_eq!(says("self.items is immutably borrowed. You can’t change it or borrow it mutably here."), at("self.items", All, &[Assign, BorrowMut]));
        assert_eq!(says("No change or mutable borrow of self.items."), at("self.items", All, &[Assign, BorrowMut]));
        assert_eq!(says("L8 reserves a mutable borrow of *r. Until the call starts, you can read *r, but you can’t change it or borrow it mutably."), at("*r", All, &[Assign, BorrowMut]));
        assert_eq!(says("L8 reserves a mutable borrow of *r. Read only until the call starts."), at("*r", All, &[Assign, BorrowMut]));
        assert_eq!(says("L8 reserves a mutable borrow of *r. Read only here."), at("*r", All, &[Assign, BorrowMut]));
        assert_eq!(says("You can’t read this binding again before it goes out of scope."), at("v", All, &[Read]));
        assert_eq!(says("You can’t read b, but it still owns its allocation."), at("b", All, &[Read]));
        assert_eq!(says("While r borrows the String in o immutably, you can’t move, replace or mutably borrow o or reassign that part."), at("o", Some, &[Move, Assign, BorrowMut]));
        assert_eq!(read("You can’t frob s here.", "s").unread.len(), 1);
    }
}
