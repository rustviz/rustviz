//! What a page says, as facts: the tables of the corpus tests ask for these,
//! not for sentences. The plugin hands over its claims as data
//! (`RV_CLAIMS=1`): for each mark the sentences of its text with their kind,
//! places, lines and conditions. A [`Fact`] is what a table states about
//! Rust; `holds` is the one place that knows which claims say it. So a
//! sentence can be reworded, or two claims become one, without a change to a
//! table.
//!
//! A text is quoted only where the wording itself was decided
//! (maintainer-tools, docs/rustviz3/tooltip-style.md).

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
    /// It is dropped here, on every way or on those of the condition.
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
    /// The rest can still be used.
    StillUsable(&'static str),
    /// (At the variable's name.) Its type is `Copy`: assigning it copies it.
    CopyType(&'static str),
    /// Its type isn't `Copy`: assigning it to another variable moves it.
    MoveType(&'static str),
    /// Its type isn't `Copy`, and it can't move out of what it is a part of.
    CantMoveOut(&'static str),
    /// It must be `mut`, and this is the first line that needs it (0: any line).
    MustBeMut(&'static str, usize),
    /// Its `let`, pattern or parameter has no `mut`.
    NotMut(&'static str),
    /// It has no `mut`, and holds a mutable reference.
    HoldsMutRef(&'static str),
    /// It has a text at all.
    Anything,
    /// The fact holds on some of the ways here, and the text names them.
    Sometimes(&'static Fact),
    /// The fact holds on the ways this piece of source names.
    On(&'static str, &'static Fact),
}
pub use Fact::*;

/// One sentence of a mark.
struct Said<'a> { when: Vec<&'a str>, kind: &'a str, of: &'a Value, /** What holds from this line on. */ from: bool }

fn said<'a>(sentences: &'a Value) -> Vec<Said<'a>> {
    fn open<'a>(claim: &'a Value, when: Vec<&'a str>, from: bool, out: &mut Vec<Said<'a>>) {
        let (kind, of) = match claim {
            Value::String(s) => (s.as_str(), &Value::Null),
            Value::Object(o) => { let (k, v) = o.iter().next().expect("a claim has a kind"); (k.as_str(), v) }
            _ => return,
        };
        // ("x may move to y": the same claim, on some of the ways.)
        if kind == "May" { let mut when = when; when.push("may"); return open(of, when, from, out); }
        // (Two forms hold another claim.)
        if let Some(inner) = of.get("claim") {
            let mut when = when;
            when.extend(of.get("when").and_then(Value::as_str));
            return open(inner, when, from || kind == "FromLine", out);
        }
        let mut when = when;
        when.extend(of.get("when").and_then(Value::as_str));
        out.push(Said { when, kind, of, from });
    }
    let mut out = vec![];
    for s in sentences.as_array().into_iter().flatten() {
        open(&s["claim"], s.get("when").and_then(Value::as_str).into_iter().collect(), false, &mut out);
    }
    out
}

/// Every name in a part of a claim.
fn names(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) if o.contains_key("text") => {
            let text = o["text"].as_str().unwrap_or("");
            // ("the value inside Some": the words don't say whose, the data does: some part of it.)
            match o.get("var").and_then(Value::as_str) {
                Some(var) if text.contains(" inside ") => if !text.contains(" points to") && !text.contains(" behind ") { out.push(format!("{var}.?")) },
                _ => out.push(text.to_owned()),
            }
        }
        Value::Object(o) => o.values().for_each(|v| names(v, out)),
        Value::Array(a) => a.iter().for_each(|v| names(v, out)),
        _ => {}
    }
}

/// Whether a claim's name means this place: `s from L3` is `s`, and what is
/// said of `the value inside s` is said of a part of `s`.
fn is(name: &str, place: &str) -> bool {
    let bare = |n: &str| {
        // (`what q points to`, `what b holds`: `*q`, `*b`.)
        let n = n.strip_prefix("what ").map_or(n, |n| n.trim_end_matches(" points to").trim_end_matches(" holds"));
        // (`x₂` is the second `x` of the page; the text calls it `x from L4`. The mark says which.)
        // (`the field 0 of the value inside p`, `an element of v`: a part of the last name.)
        // (`the Vec behind v`, `what v points to`, `the String in b`: `*v`, `*b`.)
        let n = [" behind ", " in "].iter().find_map(|w| n.strip_prefix("the ").and_then(|n| n.split_once(w)).map(|x| x.1)).unwrap_or(n);
        let n = n.strip_prefix("what ").and_then(|n| n.strip_suffix(" points to").or(n.strip_suffix(" holds"))).unwrap_or(n);
        let n = n.split(" from L").next().unwrap_or(n).trim_end_matches(|c| ('₀'..='₉').contains(&c));
        n.rsplit(" of ").next().unwrap_or(n).trim_start_matches("the value inside ").trim_start_matches("the ").to_owned()
    };
    let (name, place) = (bare(&name.replace('’', "'")), bare(place));
    if let Some(root) = name.strip_suffix(".?") { return place.trim_start_matches('*').split(['.', '[']).next() == Some(root); }
    place.is_empty() || name == place || name.trim_start_matches('*') == place.trim_start_matches('*')
}

/// `the value inside Some` names no variable: the place it stands for says
/// whose it is, and here the name says it too (`the value inside Some of t.0`).
pub fn rooted(claims: &mut Value) {
    fn whole<'a>(v: &'a Value, out: &mut Vec<(u64, &'a str)>) {
        match v {
            Value::Object(o) => match (&v["text"], v["place"]["local"].as_u64()) {
                (Value::String(text), Some(local)) => if v["place"]["projection"].as_array().is_some_and(Vec::is_empty) { out.push((local, text)) },
                _ => o.values().for_each(|v| whole(v, out)),
            },
            Value::Array(a) => a.iter().for_each(|v| whole(v, out)),
            _ => {}
        }
    }
    fn say(v: &mut Value, root: &dyn Fn(u64) -> Option<String>) {
        match v {
            Value::Object(o) => if let (Some(Value::String(text)), Some(place)) = (o.get("text"), o.get("place")) {
                let of_variant = ["the value inside ", "one of the values inside ", "the field "].iter().any(|s| text.starts_with(s))
                    && text.rsplit(' ').next().is_some_and(|n| n.starts_with(char::is_uppercase));
                let Some(root) = place["local"].as_u64().filter(|_| of_variant).and_then(root) else { return };
                let fields = place["projection"].as_array().into_iter().flatten().take_while(|p| p.get("downcast").is_none())
                    .filter_map(|p| p["field"].as_u64()).map(|n| format!(".{n}")).collect::<String>();
                let text = format!("{text} of {root}{fields}");
                o.insert("text".to_owned(), Value::String(text));
            } else { o.values_mut().for_each(|v| say(v, root)) },
            Value::Array(a) => a.iter_mut().for_each(|v| say(v, root)),
            _ => {}
        }
    }
    let before = claims.clone();
    let mut page = vec![];
    whole(&before, &mut page);
    for (id, said) in claims.as_object_mut().into_iter().flatten() {
        let mut here = vec![];
        whole(&before[id], &mut here);
        // (Functions number their variables alike: the mark's own sentences know best, then its columns.)
        let labels: Vec<&str> = id.split('@').next().unwrap_or(id).split('>').map(|l| l.split(['.', '[']).next().unwrap_or(l)).collect();
        say(said, &|local| {
            let of = |all: &[(u64, &str)], ok: &dyn Fn(&str) -> bool| all.iter().find(|(l, n)| *l == local && ok(n)).map(|(_, n)| (*n).to_owned());
            of(&here, &|_| true).or_else(|| of(&page, &|n| labels.iter().any(|l| is(n, l)))).or_else(|| of(&page, &|_| true))
        });
    }
}

impl Said<'_> {
    /// One of the names in this field.
    fn has(&self, field: &str, place: &str) -> bool {
        let mut all = vec![];
        names(&self.of[field], &mut all);
        all.iter().any(|n| is(n, place)) || place.is_empty() && !self.of[field].is_null()
    }
    fn how(&self, how: How) -> bool {
        match how { Either => true, Shared => self.of["how"] == "Shared", Mutable => self.of["how"] == "Mutable" }
    }
    /// The part of a sum type: `{"to": {"Place": …}}` or `{"to": "Caller"}`.
    fn variant(&self, field: &str) -> &str {
        match &self.of[field] { Value::String(s) => s, Value::Object(o) => o.keys().next().map_or("", String::as_str), _ => "" }
    }
    /// Where something goes: a place, a function, or the caller.
    fn goes(&self, to: &str) -> bool {
        // (Without the variable the data adds to a name.)
        fn plain(v: &Value) -> Value {
            match v {
                Value::Object(o) => Value::Object(o.iter().filter(|(k, _)| *k != "var").map(|(k, v)| (k.clone(), plain(v))).collect()),
                Value::Array(a) => a.iter().map(plain).collect(),
                v => v.clone(),
            }
        }
        let text = plain(&self.of["to"]).to_string();
        to.is_empty() || self.has("to", to) || to == "drop" && matches!(self.variant("to"), "Drop" | "DropHere") || text.contains(&format!("\"{to}\"")) || to == "caller" && (self.variant("to").ends_with("Caller") || self.kind.contains("ToCaller"))
    }
}

/// Whether a mark's sentences say it.
pub fn holds(sentences: &Value, fact: &Fact) -> bool {
    let all = said(sentences);
    if let On(cond, inner) = fact {
        // (Behind a guard, and where ways have met again, the text says "may" and no condition.)
        let on: Vec<&Said> = all.iter().filter(|s| s.when.iter().any(|w| *w == "may" || w.starts_with("In this arm") || w.replace('’', "'").contains(cond))).collect();
        return any(&on, inner) || perhaps(&all, inner);
    }
    if matches!(fact, Sometimes(Drops(x)) if holds(sentences, &MayDrop(x))) { return true; }
    if let Sometimes(inner) = fact { return any(&all.iter().filter(|s| !s.when.is_empty()).collect::<Vec<_>>(), inner) || perhaps(&all, inner); }
    any(&all.iter().collect::<Vec<_>>(), fact)
}

/// The claims that say "may" themselves.
fn perhaps(all: &[Said], fact: &Fact) -> bool {
    let all: Vec<&Said> = all.iter().collect();
    match *fact {
        Drops(x) => any(&all, &MayDrop(x)),
        Ends(x, how) => all.iter().any(|s| s.kind == "MayEnd" && s.has("of", x) && s.how(how)),
        NoUse(x) => any(&all, &MayBeGone(x)),
        _ => false,
    }
}

fn any(all: &[&Said], fact: &Fact) -> bool {
    // A sentence without a name goes on about the one before it.
    let about = |i: usize, x: &str| all[..=i].iter().rev().find_map(|s| ["what", "whole"].iter().find(|f| !s.of[**f].is_null()).map(|f| s.has(f, x))).unwrap_or(false);
    all.iter().enumerate().any(|(i, s)| match *fact {
        Ends(x, how) => match s.kind {
            "BorrowEnds" => s.has("of", x) && s.how(how),
            "NotBorrowedAfter" | "MayEnd" => s.has("of", x),
            // ("value and rest borrow list. Neither is used after this line, so both borrows end here.")
            "AllEnd" => i > 0 && all[i - 1].kind == "BorrowMade" && all[i - 1].has("what", x) && all[i - 1].how(how),
            // (Made and over on one line.)
            "BorrowMade" => s.has("what", x) && s.how(how) && matches!(s.variant("then"), "OnlyHere" | "ForLoop" | "ResultKeeps" | "ResultOver"),
            // (Its line says from here on what an owner can do again.)
            "Holds" | "IsReference" | "Is" | "IsBorrowing" | "HoldsBorrowing" | "NotUsedAnyMore" => s.from && s.has("what", x),
            // (The value that held it ends, and with it the reference itself.)
            "NotUsedAfter" => x.starts_with('*') && s.has("what", x),
            _ => false,
        },
        Borrows(x, how) => match s.kind {
            "BorrowMade" | "LoopKeeps" | "ForResult" | "ResultBorrows" | "ResultInto" | "ClosureBorrows" => s.has("what", x) && s.how(how),
            "CallerGetsFrom" => s.has("from", x),
            "CallerGetsRef" => s.has("to", x),
            "HolderBorrows" | "ItBorrows" | "StillBorrows" | "IsBorrowing" | "HoldsBorrowing" => s.has("borrows", x),
            "HoldsClosure" => s.has("catches", x),
            "ItCatches" | "KeepsBorrowed" | "StaysBorrowed" => s.has("what", x),
            _ => false,
        },
        Lent(x, how) => s.kind == "Borrowed" && s.has("what", x) && s.how(how) || s.kind == "Restricted" && s.has("what", x) && matches!(how, Either),
        NoUse(x) => match s.kind {
            "Restricted" => s.has("what", x) && s.variant("limits") == "NoUse" || s.has("limits", x) && s.variant("limits") == "NoUse",
            "CantUseAfter" | "CantUse" | "MovedOut" | "MayLack" | "NoValue" | "DeadCodeCounts" | "Barred" | "NotInScope" => s.has("what", x),
            "PartsMovedOut" => s.has("whole", x) || s.has("parts", x),
            // (What a move means for its source, or for the whole it is a part of.)
            "Moves" => s.has("what", x) || { let mut all = vec![]; names(&s.of["what"], &mut all); all.iter().any(|n| n.starts_with(&format!("{x}."))) },
            _ => false,
        },
        NoChange(x) => match s.kind {
            "Restricted" => s.has("what", x) || s.has("limits", x),
            "NotMut" => s.has("what", x),
            "OnlyReads" => about(i, x),
            _ => false,
        },
        Moves(x, to) => match s.kind {
            "Moves" => s.has("what", x) && s.goes(to),
            // (A field into its new struct, a value into a pattern's variable: told on the side that gets it.)
            "OwnsNow" => x.is_empty() || s.has("who", to) && !to.is_empty(),
            "Goes" => s.has("what", x) && s.goes(to) && s.of["copied"] == false,
            "GoesAlong" => (s.has("what", x) || s.has("from", x)) && (to.is_empty() || s.has("whole", to)) && s.of["copied"] == false,
            "GoesWithIt" => s.has("what", x),
            "ClosureDoes" => s.has("what", x) && to.is_empty() && matches!(s.variant("does"), "Moves" | "Returns"),
            "Arrives" => s.of["copied"] == false && s.goes(to) && s.of["inside"].as_str().is_some_and(|n| is(n, x)),
            "NextMoves" => x.is_empty() && s.goes(to),
            _ => false,
        },
        Copies(x, to) => match s.kind {
            "CopiedTo" | "CopiedToCaller" | "CopiedToCallerBorrowed" | "CopiedIntoNew" | "CopiedIntoClosure" => s.has("what", x) && s.goes(to),
            "Reads" => s.has("what", x),
            // ("longest now points to the same text as *word".)
            "SameReference" => s.has("like", x) && (to.is_empty() || s.has("who", to)),
            "ClosureDoes" => s.has("what", x) && matches!(s.variant("does"), "OnlyReads" | "Borrows"),
            "Goes" => s.has("what", x) && s.goes(to) && s.of["copied"] == true,
            "Arrives" => s.of["copied"] == true && s.goes(to) && s.of["inside"].as_str().is_some_and(|n| is(n, x)),
            "CopiedFromInside" => s.has("of", x) && s.goes(to),
            _ => false,
        },
        Gets(x) => match s.kind {
            "ComesFromOneOf" | "Gets" | "GetsNew" | "GetsNext" | "GetsResult" | "GetsFromResult" | "GetsValueOf" | "GetsAsPart" | "HoldsNow" | "HoldsClosure" | "PointsTo" | "NewReference" | "NextElement" | "OneMore"
                | "Completed" | "ClosureAt" | "Changes" | "ChangesInside" | "ChangesThrough" => s.has("what", x),
            // (What the body of a closure does, told on the variable around it.)
            "ClosureDoes" => s.has("what", x) && matches!(s.variant("does"), "Changes" | "CanChange"),
            "OwnsNow" | "SameReference" | "HolderBorrows" | "MayComeFrom" | "ArmGets" | "IfMatches" => s.has("who", x),
            "BorrowMade" => s.has("by", x) || s.has("then", x),
            "ChangesBehind" => s.has("through", x),
            "Arrives" | "Passed" | "CopiedTo" | "Goes" | "NextMoves" | "WaitsForLet" | "ResultMovesInto" | "CopiedFromInside" | "Moves" => s.has("to", x),
            "GoesAlong" => s.has("whole", x) || s.has("what", x),
            _ => false,
        },
        Drops(x) => match s.kind {
            "OutOfScope" => s.variant("drops") != "Nothing" && (s.has("what", x) || s.has("drops", x)),
            "Moves" => s.has("what", x) && matches!(s.variant("to"), "Drop" | "DropHere"),
            "Old" => matches!(s.of.as_str(), Some("Dropped" | "Then" | "Rest" | "Value")) && about(i, x),
            "RestDropped" => s.has("of", x) || s.has("of", x.split(['.', '[']).next().unwrap_or(x)),
            // (A new value takes the place of the whole one: the old one is dropped with it.)
            "GetsAsPart" => s.of["new"] == true && s.has("what", x),
            "LeftDropped" => about(i, x),
            "TemporaryDropped" => x.is_empty() || x.starts_with('('),
            "Happens" | "BorrowEnds" => s.of.to_string().contains("\"Dropped\"") && { let mut all = vec![]; names(s.of, &mut all); all.iter().any(|n| is(n, x)) },
            _ => false,
        },
        MayDrop(x) => match s.kind {
            "DroppedIfThere" | "DroppedIfNeeded" | "LeftDroppedIfAny" | "RestDropped" => about(i, x),
            "IfScopeEnds" => s.has("what", x),
            "TemporaryMaybe" | "TemporaryLeft" => x.is_empty() || x.starts_with('('),
            // (Told with the way it happens on.)
            "OutOfScope" => !s.when.is_empty() && s.variant("drops") != "Nothing" && s.has("what", x),
            "Old" => matches!(s.of.as_str(), Some("IfAny" | "Rest")) && about(i, x),
            "TemporaryDropped" => !s.of["when"].is_null(),
            _ => false,
        },
        NoDrop(x) => match s.kind {
            "OutOfScope" => s.variant("drops") == "Nothing" && s.has("what", x),
            "PartOutOfScope" | "PartMovedBefore" | "BelongsTo" => s.has("what", x),
            "NothingLeft" | "ItMovedOut" | "MovedBefore" => about(i, x),
            "Old" => matches!(s.of.as_str(), Some("HadNone" | "NoNeed" | "WasEmpty")) || s.variant_of("MovedOut") || s.variant_of("PartsMoved"),
            _ => false,
        },
        Scope(x) => matches!(s.kind, "OutOfScope" | "IfScopeEnds" | "PartOutOfScope" | "OnlyThisEnds" | "BelongsTo") && (s.has("what", x) || s.has("drops", x)),
        Gone(x) => match s.kind {
            "MovedOut" | "PartMovedBefore" => s.has("what", x),
            "PartsMovedOut" => s.has("whole", x) || s.has("parts", x),
            "MovedBefore" => s.has("moved", x) || about(i, x),
            "ItMovedOut" => about(i, x),
            // (On every way something of it is missing, not the same.)
            "MayLack" => s.of["surely"] == true && s.has("what", x),
            _ => false,
        },
        MayBeGone(x) => s.kind == "MayLack" && (s.has("what", x) || s.has("ways", x)) || matches!(s.kind, "DroppedIfThere" | "LeftDroppedIfAny") && about(i, x),
        StillUsable(x) => s.kind == "StillUsable" && s.has("what", x),
        CopyType(x) => s.kind == "Assigning" && s.of["copies"] == true && s.has("what", x),
        MoveType(x) => (s.kind == "Assigning" && s.of["copies"] == false || s.kind == "LetMoves") && s.has("what", x),
        CantMoveOut(x) => s.kind == "StaysIn" && s.has("what", x),
        MustBeMut(x, line) => s.kind == "MustBeMut" && s.has("what", x) && (line == 0 || s.of["line"] == line),
        NotMut(x) => matches!(s.kind, "IsntMut" | "OnlyHoldsMut") && s.has("what", x),
        HoldsMutRef(x) => s.kind == "OnlyHoldsMut" && s.has("what", x),
        Anything => true,
        On(_, inner) | Sometimes(inner) => any(&[*s], inner),
    })
}

impl Said<'_> {
    fn variant_of(&self, name: &str) -> bool { self.of.get(name).is_some() }
}

/// The kinds of all sentences of a mark.
pub fn kinds(sentences: &Value) -> Vec<String> { said(sentences).iter().map(|s| s.kind.to_owned()).collect() }
