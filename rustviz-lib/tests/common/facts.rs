//! What a page says, as facts: the tables of the corpus tests ask for these,
//! not for sentences. The plugin hands over its claims as data
//! (`RV_CLAIMS=1`): for each mark the sentences of its text with their kind,
//! places, lines and conditions (`rustviz-plugin/words/src/claim.rs`, the 24
//! kinds and 93 wordings of `wordings.md`). A [`Fact`] is what a table states
//! about Rust; `holds_on` is the one place that knows which claims say it. So a
//! sentence can be reworded, or two claims become one, without a change to a
//! table.

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How { Shared, Mutable, Either }
pub use How::*;

/// One fact about a variable, a field (`p.name`), or what a reference points
/// to (`*r`). An empty name stands for any.
#[derive(Clone, Copy, Debug)]
pub enum Fact {
    /// A borrow of it ends at the mark.
    Ends(&'static str, How),
    /// A borrow of it is made here, or what is made here holds one.
    Borrows(&'static str, How),
    /// It is borrowed all along the line.
    Lent(&'static str, How),
    /// It can't be read here or after this, all of it or as a whole.
    NoUse(&'static str),
    /// It can't be changed or moved.
    NoChange(&'static str),
    /// It moves (or a part of it), to there.
    Moves(&'static str, &'static str),
    /// It is read or copied, to there.
    Copies(&'static str, &'static str),
    /// It gets a value here.
    Gets(&'static str),
    /// It is dropped here, on every way or on those of a fixed introduction.
    Drops(&'static str),
    /// It is dropped if it still has a value, or on some ways only.
    MayDrop(&'static str),
    /// Its scope ends and nothing is dropped.
    NoDrop(&'static str),
    /// Its scope ends.
    Scope(&'static str),
    /// Its value (or a part) moved out before, on every way.
    Gone(&'static str),
    /// It moved out on some of the ways here.
    MayBeGone(&'static str),
    /// (At the variable's name.) Its type is `Copy`: assigning it copies it.
    CopyType(&'static str),
    /// Its type isn't `Copy`: assigning or passing it moves (or reborrows) it.
    MoveType(&'static str),
    /// Its type isn't `Copy`, and it can't move out of what it is a part of.
    CantMoveOut(&'static str),
    /// Its `let`, pattern or parameter has no `mut`.
    NotMut(&'static str),
    /// It has no `mut`, and holds a mutable reference.
    HoldsMutRef(&'static str),
    /// It has a text at all.
    Anything,
    /// The fact holds on some of the ways here ("may" or a fixed introduction).
    Sometimes(&'static Fact),
}
pub use Fact::*;

/// One sentence of a mark (unpacked from `words::Caption`'s wire JSON).
struct Said<'a> {
    /// Fixed introduction (`When ? succeeds`, `When ? returns early`, `On each pass`, `After the last pass`).
    when: Option<&'a str>,
    /// True when the sentence or its claim carries `"may": true`.
    may: bool,
    kind: &'a str,
    of: &'a Value,
}

fn said<'a>(sentences: &'a Value) -> Vec<Said<'a>> {
    fn open<'a>(claim: &'a Value, when: Option<&'a str>, may: bool, out: &mut Vec<Said<'a>>) {
        let (kind, of) = match claim {
            Value::String(s) => (s.as_str(), &Value::Null),
            Value::Object(o) => { let (k, v) = o.iter().next().expect("a claim has a kind"); (k.as_str(), v) }
            _ => return,
        };
        let may = may || of.get("may").and_then(Value::as_bool) == Some(true);
        out.push(Said { when, may, kind, of });
    }
    let mut out = vec![];
    for s in sentences.as_array().into_iter().flatten() {
        let when = s.get("when").and_then(Value::as_str);
        let may = s.get("may").and_then(Value::as_bool) == Some(true);
        open(&s["claim"], when, may, &mut out);
        for extra in s.get("also").and_then(Value::as_array).into_iter().flatten() {
            open(extra, when, may, &mut out);
        }
    }
    out
}

/// Every name in a part of a claim.
fn names(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) if o.contains_key("text") => {
            let text = o["text"].as_str().unwrap_or("");
            let is_deref_proj = o.get("place")
                .and_then(|p| p.get("projection"))
                .and_then(Value::as_array)
                .is_some_and(|p| p.first() == Some(&Value::String("deref".into())));
            // ("the value inside Some": the words don't say whose, the data does: some part of it;
            //  "the value inside b" with projection ["deref"] is `*b` of a Box.)
            match o.get("var").and_then(Value::as_str) {
                Some(var) if text.contains(" inside ") && !text.contains(" points to") && !text.contains(" behind ") => {
                    if is_deref_proj && o["place"]["projection"].as_array().is_some_and(|p| p.len() == 1) {
                        out.push(format!("*{var}"));
                    } else {
                        out.push(format!("{var}.?"));
                    }
                }
                _ => out.push(text.to_owned()),
            }
        }
        Value::Object(o) => o.values().for_each(|v| names(v, out)),
        Value::Array(a) => a.iter().for_each(|v| names(v, out)),
        _ => {}
    }
}

/// Parse a claim name into `(is_deref, is_elem, bare_place)`.
fn parse_name(raw: &str) -> (bool, bool, String) {
    let owned = raw.replace('’', "'");
    let mut s = owned.trim();
    let mut deref = false;
    let mut elem = false;
    loop {
        let prev = s;
        if let Some(rest) = s.strip_prefix('*') {
            deref = true;
            s = rest;
        }
        if let Some(inner) = s
            .strip_prefix("what ").or_else(|| s.strip_prefix("What "))
            .and_then(|s| {
                s.strip_suffix(" transitively points to")
                    .or_else(|| s.strip_suffix(" points to"))
                    .or_else(|| s.strip_suffix(" transitively pointed to"))
                    .or_else(|| s.strip_suffix(" pointed to"))
                    .or_else(|| s.strip_suffix(" holds"))
            })
        {
            deref = true;
            s = inner;
        }
        if let Some(after) = [" behind ", " in "]
            .iter()
            .find_map(|w| s.strip_prefix("the ").or_else(|| s.strip_prefix("The ")).and_then(|s| s.split_once(w)).map(|x| x.1))
        {
            deref = true;
            s = after;
        }
        for prefix in ["an element of ", "An element of ", "a slice of ", "A slice of "] {
            if let Some(rest) = s.strip_prefix(prefix) {
                elem = true;
                s = rest;
            }
        }
        for prefix in ["the value inside ", "The value inside "] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest;
            }
        }
        if let Some((before, after)) = s.rsplit_once(" of ") {
            if before.contains("element") || before.contains("slice") {
                elem = true;
            }
            s = after;
        }
        if s == prev { break; }
    }
    let s = s.split(" from L").next().unwrap_or(s).trim_end_matches(|c| ('₀'..='₉').contains(&c));
    let s = s.strip_prefix("the ").unwrap_or(s);
    (deref, elem, s.to_owned())
}

/// Whether a claim's name means this place.
/// When `allow_elem` is false, `"an element of v"` does not match `"v"` (e.g. copying `v[0]` doesn't copy `v`).
/// When `name` is behind a reference (`what r points to`), it only matches a `*` place (e.g. `*r`, `**b`), never `r` itself.
fn is_match(name: &str, place: &str, allow_elem: bool) -> bool {
    if place.is_empty() { return true; }
    let (n_deref, n_elem, n_bare) = parse_name(name);
    let (p_deref, p_elem, p_bare) = parse_name(place);
    if let Some(root) = n_bare.strip_suffix(".?") {
        return n_deref == p_deref && p_bare.split(['.', '[']).next() == Some(root);
    }
    if n_deref != p_deref { return false; }
    if n_elem && !p_elem && !allow_elem { return false; }
    n_bare == p_bare
}

fn is(name: &str, place: &str) -> bool { is_match(name, place, false) }
fn is_or_elem(name: &str, place: &str) -> bool { is_match(name, place, true) }

impl Said<'_> {
    fn has(&self, field: &str, place: &str) -> bool {
        let mut all = vec![];
        names(&self.of[field], &mut all);
        all.iter().any(|n| is(n, place)) || place.is_empty() && !self.of[field].is_null()
    }
    fn has_or_elem(&self, field: &str, place: &str) -> bool {
        let mut all = vec![];
        names(&self.of[field], &mut all);
        all.iter().any(|n| is_or_elem(n, place)) || place.is_empty() && !self.of[field].is_null()
    }
    fn how(&self, how: How) -> bool {
        match how { Either => true, Shared => self.of["how"] == "Shared", Mutable => self.of["how"] == "Mutable" }
    }
    fn how_val(v: &Value, how: How) -> bool {
        match how { Either => true, Shared => v == "Shared", Mutable => v == "Mutable" }
    }
    /// The part of a sum type: `{"to": {"Place": …}}` or `{"to": "Caller"}`.
    fn variant(&self, field: &str) -> &str {
        match &self.of[field] { Value::String(s) => s, Value::Object(o) => o.keys().next().map_or("", String::as_str), _ => "" }
    }
    /// Where something goes: a place, a function, a closure/async block, or the caller.
    /// When the mark is an arrow to `to_col`, `To::New` ("the new array/User") and
    /// `To::Capture` ("the closure"/"the async block") name that arrow's destination.
    fn goes(&self, to: &str, to_col: Option<&str>) -> bool {
        fn plain(v: &Value) -> Value {
            match v {
                Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| *k != "var").map(|(k, v)| (k.clone(), plain(v))).collect()),
                Value::Array(a) => a.iter().map(plain).collect(),
                v => v.clone(),
            }
        }
        if to.is_empty() { return true; }
        if self.has("to", to) { return true; }
        let text = plain(&self.of["to"]).to_string();
        if to == "drop" && self.of["to"]["Into"] == "drop" { return true; }
        if text.contains(&format!("\"{to}\"")) { return true; }
        if to == "caller" && (self.variant("to") == "Caller" || self.of["to_caller"] == true || self.kind == "CopiedIntoNew") {
            return true;
        }
        if let Some(dest) = to_col {
            if is(dest, to) && (self.variant("to") == "New"
                || matches!(self.of["to"]["Into"].as_str(), Some("the closure" | "the async block"))
                || self.kind == "CopiedIntoNew")
            {
                return true;
            }
        }
        false
    }
    /// Whether this sentence is qualified ("may" or a fixed introduction).
    fn qualified(&self) -> bool { self.may || self.when.is_some() }
}

/// Whether a mark's sentences say `fact` (without knowing the mark's column).
pub fn holds(sentences: &Value, fact: &Fact) -> bool { holds_on(None, None, sentences, fact) }

/// Whether a mark on column `col` (and arrow destination `to_col`, if any) states `fact`.
pub fn holds_on(col: Option<&str>, to_col: Option<&str>, sentences: &Value, fact: &Fact) -> bool {
    let all = said(sentences);
    if let Sometimes(inner) = fact {
        let qual: Vec<&Said> = all.iter().filter(|s| s.qualified()).collect();
        return any(col, to_col, &qual, inner, true) || perhaps(col, to_col, &all, inner);
    }
    any(col, to_col, &all.iter().collect::<Vec<_>>(), fact, false)
}

/// The claims that express "may" / conditional semantics themselves.
fn perhaps(col: Option<&str>, to_col: Option<&str>, all: &[Said], fact: &Fact) -> bool {
    let all: Vec<&Said> = all.iter().collect();
    match *fact {
        Drops(x) => any(col, to_col, &all, &MayDrop(x), false),
        Ends(x, how) => all.iter().any(|s| s.kind == "BorrowEnds" && s.may && s.has_or_elem("of", x) && s.how(how)),
        NoUse(x) => any(col, to_col, &all, &MayBeGone(x), false),
        _ => false,
    }
}

/// For drop/scope consequences without their own `what` (`ItsDropped`, `DroppedIfThere`, `ItMovedOut`):
/// determine if the consequence at index `i` is about `x`.
/// On a part column (e.g. `user1.email`), `OutOfScope` names the whole local (`user1`),
/// while `ItsDropped` on that dot drops the part (`user1.email`), not the whole.
fn drop_about(col: Option<&str>, all: &[&Said], i: usize, x: &str) -> bool {
    if x.is_empty() { return true; }
    let prior_root = all[..=i].iter().rev().find_map(|s| {
        if s.kind == "OutOfScope" {
            let mut v = vec![];
            names(&s.of["what"], &mut v);
            v.into_iter().next()
        } else {
            None
        }
    });
    if let Some(c) = col {
        let col_bare = parse_name(c).2;
        if let Some(root) = &prior_root {
            let root_bare = parse_name(root).2;
            if col_bare.starts_with(&format!("{root_bare}.")) || col_bare.starts_with(&format!("{root_bare}[")) {
                return is(c, x);
            }
        } else {
            return is(c, x);
        }
    }
    if let Some(root) = prior_root {
        return is(&root, x);
    }
    all[..=i].iter().rev().find_map(|s| {
        ["what", "whole"].iter().find(|f| !s.of[**f].is_null()).map(|f| s.has(f, x))
    }).unwrap_or(false)
}

fn any(col: Option<&str>, to_col: Option<&str>, all: &[&Said], fact: &Fact, in_sometimes: bool) -> bool {
    // HoldsMutRef requires BOTH PassingMutable (it is a &mut) AND NotMut (it has no `mut`).
    if let HoldsMutRef(x) = *fact {
        return all.iter().any(|s| s.kind == "PassingMutable" && s.has("what", x))
            && all.iter().any(|s| s.kind == "NotMut" && s.has("what", x));
    }
    all.iter().enumerate().any(|(i, s)| match *fact {
        Ends(x, how) => match s.kind {
            "BorrowEnds" => s.has_or_elem("of", x) && s.how(how),
            "BorrowMade" => s.has_or_elem("what", x) && s.how(how) && s.variant("then") == "OnlyHere",
            _ => false,
        },
        Borrows(x, how) => match s.kind {
            "BorrowMade" | "Reserved" | "UntilDrop" => s.has_or_elem("what", x) && s.how(how),
            "GetsNew" => s.of["supply"].get("Reference").is_some_and(|r| {
                let mut ns = vec![];
                names(&r["lenders"], &mut ns);
                Said::how_val(&r["how"], how) && (x.is_empty() || ns.iter().any(|n| is_or_elem(n, x)))
            }),
            "Capture" => s.of["mode"].get("Reference").is_some_and(|h| Said::how_val(h, how) && s.has_or_elem("place", x)),
            "IsBorrowing" => matches!(how, Either) && s.has_or_elem("borrows", x),
            "Signature" => matches!(how, Either) && s.has_or_elem("inputs", x),
            _ => false,
        },
        Lent(x, how) => match s.kind {
            "Borrowed" | "Reserved" | "UntilDrop" => s.has_or_elem("what", x) && s.how(how),
            _ => false,
        },
        NoUse(x) => match s.kind {
            "Borrowed" => s.has_or_elem("what", x) && s.how(Mutable),
            "MovedOut" => s.has_or_elem("what", x) || s.has("whole", x),
            "NoValue" => s.has("what", x),
            "Moves" => s.has("what", x) || {
                let mut ns = vec![];
                names(&s.of["what"], &mut ns);
                ns.iter().any(|n| n.starts_with(&format!("{x}.")))
            },
            "Capture" => s.of["mode"].get("Value").is_some_and(|v| v == "Move") && s.has("place", x),
            _ => false,
        },
        NoChange(x) => match s.kind {
            "Borrowed" | "NotMut" | "Guard" => s.has_or_elem("what", x),
            "Declared" => (s.variant("rule") == "ImmutableReference" && (s.has("what", x) || s.has("rule", x)))
                || (s.variant("rule") == "AlreadyAssigned" && s.has("what", x)),
            _ => false,
        },
        Moves(x, to) => match s.kind {
            "Moves" => (s.has("what", x) || (!to.is_empty() && s.has_or_elem("what", x))
                || s.of["what"]["text"].as_str().is_some_and(|w| !x.is_empty() && w.starts_with(&format!("{x}["))))
                && s.goes(to, to_col),
            "Capture" => s.of["mode"].get("Value").is_some_and(|v| v == "Move")
                && s.has("place", x) && (to.is_empty() || s.has("by", to)),
            _ => false,
        },
        Copies(x, to) => match s.kind {
            "CopiedTo" | "CopiedIntoNew" => (s.has("what", x)
                || (!to.is_empty() && s.has_or_elem("what", x))
                || s.of["what"]["text"].as_str().is_some_and(|w| !x.is_empty() && !to.is_empty() && w.starts_with(&format!("{x}["))))
                && s.goes(to, to_col),
            "Reads" => to.is_empty() && s.of["discriminant"] != true && s.has("what", x),
            "Capture" => s.of["mode"].get("Value").is_some_and(|v| v == "Copy")
                && s.has("place", x) && (to.is_empty() || s.has("by", to)),
            _ => false,
        },
        Gets(x) => match s.kind {
            "GetsNew" | "Changes" | "ChangesThrough" | "RawPointer" => s.has("what", x),
            "CallerGetsThis" => x.is_empty() || x == "caller",
            "ResultIsTemporary" => x.is_empty() || x.starts_with('('),
            "Passed" => s.has("to", x),
            "Moves" => s.of["to"].get("Place").is_some() && s.has("to", x),
            "CopiedTo" => s.of["into"] != true && s.of["to_caller"] != true && s.has("to", x),
            "BorrowMade" => (matches!(s.variant("by"), "Holder" | "Holders" | "Closure" | "AsyncBlock") && s.has("by", x))
                || (s.variant("then") == "For" && s.has("then", x)),
            _ => false,
        },
        Drops(x) => match s.kind {
            "Moves" => (in_sometimes || !s.may) && s.has("what", x) && s.of["to"]["Into"] == "drop",
            "OldDropped" => (in_sometimes || !s.may) && s.of["conditional"] != true && s.has("of", x),
            "ItsDropped" => (in_sometimes || !s.may) && drop_about(col, all, i, x),
            _ => false,
        },
        MayDrop(x) => match s.kind {
            "DroppedIfThere" => drop_about(col, all, i, x),
            "OldDropped" => (s.of["conditional"] == true || s.qualified()) && s.has("of", x),
            "ItsDropped" => s.qualified() && drop_about(col, all, i, x),
            "Moves" => s.qualified() && s.has("what", x) && s.of["to"]["Into"] == "drop",
            _ => false,
        },
        NoDrop(x) => match s.kind {
            "OutOfScope" => {
                let matches_subj = s.has("what", x) || col.is_some_and(|c| {
                    let cb = parse_name(c).2;
                    let mut v = vec![];
                    names(&s.of["what"], &mut v);
                    v.first().is_some_and(|r| {
                        let rb = parse_name(r).2;
                        (cb.starts_with(&format!("{rb}.")) || cb.starts_with(&format!("{rb}["))) && is(c, x)
                    })
                });
                matches_subj && !all[i + 1..].iter().take_while(|n| n.kind != "OutOfScope")
                    .any(|n| matches!(n.kind, "ItsDropped" | "DroppedIfThere"))
            }
            "ItMovedOut" => drop_about(col, all, i, x),
            "PartMoved" => s.has("what", x),
            _ => false,
        },
        Scope(x) => s.kind == "OutOfScope" && s.has("what", x),
        Gone(x) => match s.kind {
            "MovedOut" => !s.may && (s.has("what", x) || s.has("whole", x)),
            "NoValue" => !s.may && s.has("what", x),
            "ItMovedOut" => drop_about(col, all, i, x),
            "PartMoved" => s.has("what", x),
            _ => false,
        },
        MayBeGone(x) => match s.kind {
            "MovedOut" => s.may && (s.has("what", x) || s.has("whole", x)),
            "NoValue" => s.may && s.has("what", x),
            "DroppedIfThere" => drop_about(col, all, i, x),
            _ => false,
        },
        CopyType(x) => s.kind == "Assigning" && s.of["copies"] == true && s.has("what", x),
        MoveType(x) => (s.kind == "Assigning" && s.of["copies"] == false || s.kind == "PassingMutable") && s.has("what", x),
        CantMoveOut(x) => s.kind == "Declared" && match s.variant("rule") {
            "ImmutableReference" => s.of["rule"]["ImmutableReference"]["pointee_copy"] == false
                && s.has("rule", x),
            "BehindReference" | "ThroughIndex" | "HasDrop" => s.has("what", x) || s.has("rule", x),
            _ => false,
        },
        NotMut(x) => s.kind == "NotMut" && s.has("what", x),
        HoldsMutRef(_) => unreachable!(),
        Anything => true,
        Sometimes(inner) => any(col, to_col, &[*s], inner, true),
    })
}

/// The kinds of all sentences of a mark.
pub fn kinds(sentences: &Value) -> Vec<String> { said(sentences).iter().map(|s| s.kind.to_owned()).collect() }

#[cfg(test)]
mod unit {
    use super::*;
    use serde_json::json;

    #[test]
    fn moving_through_a_shared_reference_depends_on_its_target() {
        for copies in [true, false] {
            let h = json!([{"claim":{"Declared":{
                "what":{"text":"r"},
                "rule":{"ImmutableReference":{"target":{"text":"what r points to"},"pointee_copy":copies}}
            }}}]);
            assert_eq!(holds(&h, &CantMoveOut("*r")), !copies);
            assert!(!holds(&h, &CantMoveOut("r")));
            assert!(!holds(&h, &CantMoveOut("*other")));
        }
    }

    #[test]
    fn deref_and_element_names_stay_distinct_from_owner() {
        let reborrow = json!([{"claim": {"BorrowMade": {
            "by": {"Call": "push"}, "what": {"text": "what an element of k points to"},
            "how": "Mutable", "then": "OnlyHere", "reborrow": true
        }}}]);
        assert!(!holds(&reborrow, &Borrows("k", Mutable)));
        assert!(holds(&reborrow, &Borrows("*k", Mutable)));

        for past in ["what r pointed to","what r transitively pointed to"] {
            assert!(is(past, "*r"));
            assert!(!is(past, "r"));
            assert!(!is(past, "*s"));
        }

        let trans = json!([{"claim": {"BorrowMade": {
            "by": {"Call": "println!"}, "what": {"text": "what b transitively points to"},
            "how": "Shared", "then": "OnlyHere", "reborrow": true
        }}}]);
        assert!(holds(&trans, &Borrows("**b", Shared)));
        assert!(!holds(&trans, &Borrows("b", Shared)));

        let copy_elem = json!([{"claim": {"CopiedTo": {
            "what": {"text": "an element of v"}, "to": {"text": "the caller"},
            "into": false, "to_caller": true
        }}}]);
        assert!(!holds(&copy_elem, &Copies("v", "")));
        assert!(holds(&copy_elem, &Copies("v", "caller")));
    }

    #[test]
    fn holds_mut_ref_requires_both_passing_mutable_and_not_mut() {
        let mut_binding = json!([{"claim": {"PassingMutable": {"what": {"text": "r"}}}}]);
        assert!(!holds(&mut_binding, &HoldsMutRef("r")));
        assert!(holds(&mut_binding, &MoveType("r")));

        let immut_binding = json!([
            {"claim": {"PassingMutable": {"what": {"text": "r"}}}},
            {"claim": {"NotMut": {"what": {"text": "r"}}}},
        ]);
        assert!(holds(&immut_binding, &HoldsMutRef("r")));
    }

    #[test]
    fn part_drop_attributes_to_part_column_not_whole() {
        let field_drop = json!([
            {"claim": {"OutOfScope": {"what": {"text": "user1"}}}},
            {"claim": {"ItsDropped": {"noun": "String"}}},
        ]);
        assert!(holds_on(Some("user1.email"), None, &field_drop, &Drops("user1.email")));
        assert!(!holds_on(Some("user1.email"), None, &field_drop, &Drops("user1")));
        assert!(!holds_on(Some("user1.email"), None, &field_drop, &Drops("user1.username")));
        assert!(holds_on(Some("user1"), None, &field_drop, &Drops("user1")));
    }

    #[test]
    fn conditional_drop_is_not_unconditional_drops() {
        let may_drop = json!([
            {"may": true, "claim": {"OutOfScope": {"what": {"text": "s"}}}},
            {"may": true, "claim": {"ItsDropped": {"noun": "String"}}},
        ]);
        assert!(!holds(&may_drop, &Drops("s")));
        assert!(holds(&may_drop, &MayDrop("s")));
        assert!(holds(&may_drop, &Sometimes(&Drops("s"))));
    }
}
