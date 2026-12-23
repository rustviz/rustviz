//! What rustc says about a function: which code can run after which, and what
//! each instruction does to each place. It comes from the plugin's record of
//! the compiler (`rustviz-plugin/src/rustc_events.rs`), which knows nothing
//! of the drawing; every rule that says "rustc" asks here.

use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// An instruction: its block, and its place in the block.
pub type At = (usize, usize);

pub fn at(v: &Value) -> Option<At> { Some((v.get(0)?.as_u64()? as usize, v.get(1)?.as_u64()? as usize)) }

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step { Deref, Field(usize), Variant(usize), Other(String) }

/// A variable or a part of one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place { pub local: usize, pub path: Vec<Step> }

impl Place {
    pub fn read(v: &Value) -> Option<Self> {
        let path = v["projection"].as_array()?.iter().map(|s| {
            if s.as_str().is_some_and(|s| s.eq_ignore_ascii_case("deref")) { return Step::Deref }
            let Some((name, n)) = s.as_object().and_then(|o| o.iter().next()) else { return Step::Other(s.to_string()) };
            match (name.as_str(), n.as_u64()) {
                ("field", Some(n)) => Step::Field(n as usize),
                ("downcast", Some(n)) => Step::Variant(n as usize),
                _ => Step::Other(s.to_string()),
            }
        }).collect();
        Some(Place { local: v["local"].as_u64()? as usize, path })
    }
    /// It is `part`, or `part` is in it.
    pub fn has(&self, part: &Place) -> bool { self.local == part.local && part.path.starts_with(&self.path) }
    /// One of the two is in the other.
    pub fn meets(&self, other: &Place) -> bool { self.has(other) || other.has(self) }
    pub fn behind_pointer(&self) -> bool { self.path.contains(&Step::Deref) }
}

/// What an instruction does to a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Act { Move, Copy, Borrow, Drop, Write, Dead }

#[derive(Clone, Debug)]
pub struct Deed {
    pub act: Act,
    pub place: Place,
    /// Of a drop: the parts that have something to drop, itself included.
    pub glue: Vec<Place>,
    /// The drop makes room for a new value.
    pub replaces: bool,
    /// A loan that can't change the value.
    pub shared: bool,
    /// The part of a tuple, struct or variant that is made of it.
    pub part: Option<usize>,
}

/// What a place holds at one point of one way through the code.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holds {
    Nothing,
    /// A variant like `Some`, whose every part is taken out.
    Emptied(BTreeSet<Vec<Step>>),
    All,
    /// All but these parts.
    Without(BTreeSet<Vec<Step>>),
}

/// What it holds at a point, over all ways that come there.
pub type Ways = BTreeSet<Holds>;

pub struct Body {
    pub id: u64,
    pub name: String,
    raw: Value,
    /// The code that can run after each instruction that can run.
    pub next: BTreeMap<At, Vec<At>>,
    /// Edges back to the start of a loop.
    pub back: BTreeSet<(At, At)>,
    deeds: BTreeMap<At, Vec<Deed>>,
    /// What only one way out of an instruction does.
    on_the_way: BTreeMap<(At, At), Vec<Deed>>,
    /// How many parts each variant has of the enum that a place holds, where
    /// the code tests it.
    arity: BTreeMap<(Place, usize), usize>,
    /// The last byte of each source line.
    ends_of_lines: Vec<usize>,
    source: String,
    previous: BTreeMap<At, Vec<At>>,
    /// The ways out of a `match` on which its value is a variant with nothing
    /// to drop, and the instructions that write one.
    empty_ways: BTreeMap<(At, At), Place>,
    empty_writes: BTreeMap<At, Place>,
    computed: BTreeSet<At>,
    lines: BTreeMap<At, usize>,
    cleanups: BTreeSet<At>,
    stands: RefCell<BTreeMap<At, BTreeSet<usize>>>,
}

impl Body {
    pub fn read(raw: &Value, source: &str) -> Self {
        let mut b = Body { id: raw["body"].as_u64().unwrap(), name: raw["name"].as_str().unwrap_or("").to_owned(), raw: raw.clone(),
            next: BTreeMap::new(), back: BTreeSet::new(), deeds: BTreeMap::new(), on_the_way: BTreeMap::new(), arity: BTreeMap::new(),
            ends_of_lines: source.match_indices('\n').map(|(i, _)| i).collect(), previous: BTreeMap::new(), empty_ways: BTreeMap::new(), empty_writes: BTreeMap::new(), computed: BTreeSet::new(),
            lines: BTreeMap::new(), cleanups: BTreeSet::new(), stands: RefCell::default(), source: source.to_owned() };
        b.edges();
        b.loops();
        b.events();
        b.empties();
        b.lines = b.instructions().filter_map(|l| b.rows(l).filter(|r| r.0 == r.1).map(|r| (l, r.0))).collect();
        b.cleanups = b.instructions().filter(|l| b.ends_scope(*l)).collect();
        b
    }

    fn events_raw(&self) -> &[Value] { self.raw["events"].as_array().map_or(&[], Vec::as_slice) }
    pub fn blocks(&self) -> &[Value] { self.raw["blocks"].as_array().map_or(&[], Vec::as_slice) }
    fn var(&self, local: usize) -> &Value { &self.raw["vars"][local] }
    pub fn is_parameter(&self, local: usize) -> bool { self.var(local)["arg"].as_bool() == Some(true) }
    pub fn is_reference(&self, local: usize) -> bool { self.var(local)["ref"].as_bool() == Some(true) }
    /// Its author named it; the others are the compiler's own.
    pub fn is_named(&self, local: usize) -> bool { self.var(local)["user"].as_bool() == Some(true) }
    pub fn type_of(&self, local: usize) -> &str { self.var(local)["ty"].as_str().unwrap_or("") }
    fn site(&self, l: At) -> &Value { &self.raw["sites"][format!("bb{}[{}]", l.0, l.1)] }
    /// The rows of a variable's `let`, from its name to the statement's end.
    /// (A parameter has none, nor has a name in an arm, an `if let` or a `for`.)
    pub fn declared(&self, local: usize) -> Option<(usize, usize)> {
        let r = self.var(local)["source"]["line"].as_u64()? as usize;
        let until = &self.source[..self.var(local)["source"]["span"][0].as_u64()? as usize];
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let from = until.match_indices("let").map(|m| m.0).filter(|i| !until[..*i].ends_with(word) && !until[i + 3..].starts_with(word)).last()?;
        let tests = ["if", "while", "&&", "||"].iter().any(|w| until[..from].trim_end().ends_with(w));
        (!tests && !until[from..].contains(['=', ';'])).then(|| (r, self.statement_ends(r)))
    }
    /// The steps from row `r` into what ends the scopes there, as far as `l`.
    pub fn exits(&self, r: usize, l: At) -> Vec<(At, At)> {
        let (mut out, mut seen, mut work) = (Vec::new(), BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            for &from in self.previous.get(&x).into_iter().flatten() {
                if self.line(from) == Some(r) && !self.is_cleanup(from) { out.push((from, x)); }
                else if self.line(from).is_none() || self.is_cleanup(from) { if seen.insert(from) { work.push(from); } }
            }
        }
        out
    }
    /// The rows of its text, the first and the last.
    fn rows(&self, l: At) -> Option<(usize, usize)> {
        let site = self.site(l);
        // (A macro's own text is elsewhere: its call's is meant.)
        let text = &site[if site["macros"].as_array().is_some_and(|m| !m.is_empty()) { "callsite" } else { "span" }];
        let row = |byte: usize| 1 + self.ends_of_lines.partition_point(|e| *e < byte);
        // (Text that is nowhere, of what the compiler adds, is 0 to 0.)
        let (from, to) = at(text).filter(|t| t.1 > 0)?;
        Some((row(from), row(to.saturating_sub(1).max(from))))
    }
    /// The row it is written on. `None`: its text spans several, as that of
    /// a block's own value does.
    pub fn line(&self, l: At) -> Option<usize> { self.lines.get(&l).copied() }
    /// It ends what a scope holds. Its text is the scope's last brace, also
    /// where a `break` or a `return` ends it.
    pub fn is_cleanup(&self, l: At) -> bool { self.cleanups.contains(&l) }
    fn ends_scope(&self, l: At) -> bool {
        let end = at(&self.site(l)["span"]).and_then(|t| self.source.get(t.0..t.1)).is_some_and(|t| matches!(t.trim(), "}" | ";" | ""));
        let mut d = self.does(l).peekable();
        d.peek().is_some() && d.all(|d| matches!(d.act, Act::Drop | Act::Dead)) || end
    }
    /// The rows that ran last when it runs, itself included.
    pub fn ran(&self, l: At) -> BTreeSet<usize> {
        let (mut out, mut seen, mut work) = (BTreeSet::new(), BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            match self.line(x).filter(|_| !self.is_cleanup(x)) {
                Some(r) => { out.insert(r); }
                None => work.extend(self.previous.get(&x).into_iter().flatten().filter(|p| seen.insert(**p))),
            }
        }
        out
    }
    fn starts(&self, r: usize) -> usize { r.checked_sub(2).and_then(|i| self.ends_of_lines.get(i)).map_or(0, |e| e + 1) }
    fn text(&self, r: usize) -> &str { self.source[self.starts(r).min(self.source.len())..].lines().next().unwrap_or("") }
    fn jumps(&self, r: usize) -> bool { let t = self.text(r); ["return", "break", "?;", "?)", "?.", "?,"].iter().any(|w| t.contains(w)) || t.ends_with('?') }
    fn leads_to(&self, r: usize, l: At) -> bool {
        let (mut seen, mut work) = (BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            if self.line(x) == Some(r) { return true }
            work.extend(self.previous.get(&x).into_iter().flatten().filter(|p| seen.insert(**p)));
        }
        false
    }
    /// The row on which the statement that begins on row `r` ends.
    pub fn statement_ends(&self, r: usize) -> usize {
        let start = self.starts(r);
        let mut depth = 0;
        for (i, c) in self.source.char_indices().filter(|(i, _)| *i >= start) {
            match c { '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth -= 1, _ => {} }
            if depth < 0 || c == ';' && depth == 0 { return 1 + self.ends_of_lines.partition_point(|e| *e < i) }
        }
        r
    }
    /// The rows that run next.
    fn runs_next(&self, l: At) -> BTreeSet<usize> {
        let (mut out, mut seen, mut work) = (BTreeSet::new(), BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            match self.line(x).filter(|_| !self.is_cleanup(x)) {
                Some(r) => { out.insert(r); }
                None => work.extend(self.next[&x].iter().filter(|p| seen.insert(**p))),
            }
        }
        out
    }
    /// The row on which the block ends that a `break` on row `r` leaves.
    pub fn broken_ends(&self, r: usize) -> Option<usize> {
        let text = self.text(r).split("break").nth(1)?;
        let label = text.trim_start().strip_prefix('\'').map(|t| t.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or(""));
        let at = self.starts(r) + self.text(r).find("break")?;
        let mut open: Vec<usize> = Vec::new();
        for (i, c) in self.source[..at].char_indices() { match c { '{' => open.push(i), '}' => { open.pop(); } _ => {} } }
        // (The test of a `while { … } { … }` is a block itself.)
        let head = |i: usize| {
            let mut to = self.source[..i].trim_end();
            if to.ends_with('}') {
                let mut depth = 0;
                to = &to[..to.char_indices().rev().find(|(_, c)| { match c { '}' => depth += 1, '{' => depth -= 1, _ => {} } depth == 0 }).map_or(0, |x| x.0)];
            }
            to.rsplit(['\n', ';', '{', '}']).next().unwrap_or("")
        };
        let from = open.into_iter().rev().find(|i| match label {
            Some(l) => head(*i).contains(&format!("'{l}:")),
            None => head(*i).split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "loop" | "while" | "for")),
        })?;
        let mut depth = 0;
        let end = self.source[from..].char_indices().find(|(_, c)| { match c { '{' => depth += 1, '}' => depth -= 1, _ => {} } depth == 0 })?.0 + from;
        Some(1 + self.ends_of_lines.partition_point(|e| *e < end))
    }
    /// Where its text ends.
    pub fn last_row(&self, l: At) -> usize { self.rows(l).map_or(0, |r| r.1) }
    /// Every row it can be drawn on.
    pub fn may_stand_on(&self, l: At) -> BTreeSet<usize> {
        if let Some(r) = self.stands.borrow().get(&l) { return r.clone() }
        let mut out: BTreeSet<usize> = self.rows(l).into_iter().flat_map(|r| [r.0, r.1]).collect();
        // What a statement gives is there at its end, and what was there before is dropped.
        if let Some(r) = out.first().copied().filter(|_| self.does(l).any(|d| matches!(d.act, Act::Write | Act::Drop))) { out.extend(r..=self.statement_ends(r)); }
        if self.is_cleanup(l) {
            let (ran, end) = (self.ran(l), out.last().copied().unwrap_or(0));
            // (A `continue` is no instruction of its own. And a value given with
            // a `return` or a `break` can have text on other rows.)
            out.extend((1..=self.ends_of_lines.len()).filter(|r| self.jumps(*r) && self.leads_to(*r, l)));
            out.extend(ran.iter().flat_map(|r| *r..=end).filter(|r| self.text(*r).contains("continue")));
            out.extend(ran);
            // (An `else` drops what was tried before its first row runs.)
            out.extend(self.runs_next(l));
        }
        self.stands.borrow_mut().insert(l, out.clone());
        out
    }
    /// Before the code leaves the row, does every way that has the value there
    /// come to one of `ends`? (Not what is written after the drop at `l`.)
    pub fn always(&self, row: usize, l: At, held: impl Fn(At, At) -> bool, ends: &BTreeSet<At>) -> bool {
        let on = |l: At| self.line(l).filter(|_| !self.is_cleanup(l));
        let (mut later, mut work) = (BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() { work.extend(self.next[&x].iter().filter(|t| on(**t).is_none_or(|r| r == row)).filter(|t| later.insert(**t))); }
        let mut work: Vec<At> = self.instructions().filter(|l| on(*l) == Some(row) && self.previous.get(l).is_some_and(|p| p.iter().any(|p| !later.contains(p) && held(*p, *l)))).collect();
        let mut seen: BTreeSet<At> = work.iter().copied().collect();
        while let Some(l) = work.pop() {
            if ends.contains(&l) { continue }
            for &t in &self.next[&l] {
                // (It was moved away.)
                if !held(l, t) { return false }
                if on(t).is_some_and(|r| r != row) { return false }
                if seen.insert(t) { work.push(t); }
            }
        }
        true
    }
    /// Whether anything of a row runs, but for the ends of scopes.
    pub fn has_code(&self, row: usize) -> bool { self.instructions().any(|l| self.line(l) == Some(row) && !self.is_cleanup(l)) }
    /// Whether a way can leave from the middle of a row.
    pub fn leaves(&self, row: usize) -> bool { self.jumps(row) || self.text(row).contains("continue") }
    /// The macros its text was made by, outermost last.
    pub fn macros(&self, l: At) -> Vec<&str> { self.site(l)["macros"].as_array().into_iter().flatten().filter_map(|m| m[1].as_str()).collect() }
    pub fn runs(&self, l: At) -> bool { self.next.contains_key(&l) }
    /// The last instruction of its block.
    pub fn end(&self, block: usize) -> At { at(&self.blocks()[block]["end"]).unwrap() }

    /// Some `switch` names every value its subject can have: its `otherwise`
    /// never runs.
    fn never_otherwise(&self, block: &Value) -> Option<usize> {
        let switch = block["switch"].as_array().filter(|s| !s.is_empty())?;
        let other = block["otherwise"].as_u64()? as usize;
        if switch.iter().any(|s| s[1].as_u64() == Some(other as u64)) { return None }
        let number = |v: &Value| v.as_str().and_then(|s| s.parse::<i128>().ok()).or_else(|| v.as_i64().map(i128::from));
        let named: BTreeSet<i128> = switch.iter().filter_map(|s| number(&s[0])).collect();
        let tested = Place::read(&block["tested"]).filter(|p| p.path.is_empty())?;
        if self.type_of(tested.local) == "bool" && named.contains(&0) && named.contains(&1) { return Some(other) }
        let (b, end) = at(&block["end"])?;
        let read = self.events_raw().iter().filter(|e| e["k"] == "Assignment" && Place::read(&e["place"]).as_ref() == Some(&tested))
            .filter(|e| at(&e["at"]).is_some_and(|l| l.0 == b && l.1 < end)).max_by_key(|e| at(&e["at"]))?;
        let all: BTreeSet<i128> = read["variants"].as_array().filter(|v| !v.is_empty() && read["op"] == "Discriminant")?.iter().filter_map(|v| number(&v["tag"])).collect();
        all.is_subset(&named).then_some(other)
    }

    fn edges(&mut self) {
        let live = |b: usize| self.blocks().get(b).is_some_and(|b| b["real"] == true && b["cleanup"] != true);
        let mut all: BTreeMap<At, Vec<At>> = BTreeMap::new();
        for (i, b) in self.blocks().iter().enumerate().filter(|(i, _)| live(*i)) {
            let end = at(&b["end"]).unwrap();
            for j in 0..end.1 { all.insert((i, j), vec![(i, j + 1)]); }
            let mut never: Vec<usize> = b["invalid"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()).map(|v| v as usize).collect();
            never.extend(self.never_otherwise(b));
            let mut to: Vec<At> = b["targets"].as_array().into_iter().flatten().filter_map(at).filter(|t| live(t.0) && !never.contains(&t.0)).collect();
            to.dedup();
            all.insert(end, to);
        }
        // (Only what the start leads to.)
        let mut work = vec![(0, 0)];
        while let Some(l) = work.pop() {
            if self.next.contains_key(&l) { continue }
            let Some(to) = all.get(&l) else { continue };
            work.extend(to);
            self.next.insert(l, to.clone());
        }
        for (l, to) in &self.next { for t in to { self.previous.entry(*t).or_default().push(*l); } }
    }

    /// An edge to a block that every way to its start goes through.
    fn loops(&mut self) {
        let blocks: BTreeSet<usize> = self.next.keys().map(|l| l.0).collect();
        let mut over: BTreeMap<usize, BTreeSet<usize>> = blocks.iter().map(|&b| (b, if b == 0 { BTreeSet::from([0]) } else { blocks.clone() })).collect();
        let before: Vec<(usize, usize)> = self.next.iter().filter(|(l, _)| self.end(l.0) == **l).flat_map(|(l, to)| to.iter().map(move |t| (l.0, t.0))).collect();
        loop {
            let mut changed = false;
            for &b in blocks.iter().filter(|b| **b != 0) {
                let mut all = before.iter().filter(|(_, to)| *to == b).map(|(from, _)| over[from].clone());
                let mut d = all.next().map_or_else(BTreeSet::new, |first| all.fold(first, |a, b| a.intersection(&b).copied().collect()));
                d.insert(b);
                if d != over[&b] { over.insert(b, d); changed = true; }
            }
            if !changed { break }
        }
        self.back = self.next.iter().filter(|(l, _)| self.end(l.0) == **l)
            .flat_map(|(l, to)| to.iter().filter(|t| over[&l.0].contains(&t.0)).map(move |t| (*l, *t))).collect();
    }

    fn events(&mut self) {
        let raw = self.raw.clone();
        for e in raw["events"].as_array().into_iter().flatten().filter(|e| e["imaginary"] != true) {
            for (of, v) in Place::read(&e["input"]).into_iter().flat_map(|of| e["variants"].as_array().into_iter().flatten().map(move |v| (of.clone(), v))) {
                if let (Some(i), Some(n)) = (v["index"].as_u64(), v["arity"].as_u64()) { self.arity.insert((of, i as usize), n as usize); }
            }
            let (Some(l), Some(place)) = (at(&e["at"]), Place::read(&e["place"])) else { continue };
            let act = match e["k"].as_str().unwrap_or("") {
                "Move" if e["copy_type"] != true => Act::Move,
                "Move" | "Copy" => Act::Copy,
                "Borrow" | "Reservation" => Act::Borrow,
                "DropSite" => Act::Drop,
                "Assignment" | "CallResult" => Act::Write,
                "ScopeEnd" => Act::Dead,
                _ => continue,
            };
            let to = at(&e["successor"]);
            let list = match to {
                Some(to) if self.next.get(&l).is_some_and(|n| n.contains(&to)) => self.on_the_way.entry((l, to)).or_default(),
                Some(_) => continue,
                None => self.deeds.entry(l).or_default(),
            };
            list.push(Deed { act, place, replaces: e["replace"] == true, shared: e["kind"] == "Shared", part: e["ordinal"].as_u64().filter(|_| e["op"] == "Aggregate").map(|n| n as usize), glue: e["drop_parts"].as_array().into_iter().flatten().filter_map(Place::read).collect() });
        }
        // An instruction reads before it writes; storage ends last.
        for list in self.deeds.values_mut().chain(self.on_the_way.values_mut()) { list.sort_by_key(|d| d.act); }
    }

    fn empties(&mut self) {
        let raw = self.raw.clone();
        for e in raw["events"].as_array().into_iter().flatten().filter(|e| e["k"] == "Assignment") {
            let Some(l) = at(&e["at"]) else { continue };
            if matches!(e["op"].as_str(), Some("Operator" | "Discriminant")) { self.computed.insert(l); }
            if e["aggregate"]["kind"] == "enum" && e["aggregate"]["glue"] == false && e["aggregate"]["destructor"] != true { self.empty_writes.extend(Place::read(&e["place"]).map(|p| (l, p))); }
            let (Some(of), Some(variants)) = (Place::read(&e["input"]).filter(|_| e["op"] == "Discriminant"), e["variants"].as_array()) else { continue };
            let block = &self.blocks()[l.0];
            let to = |tag: &Value| block["switch"].as_array().into_iter().flatten().find(|s| s[0] == *tag).map_or(&block["otherwise"], |s| &s[1]).as_u64();
            let mut ways: BTreeMap<u64, bool> = BTreeMap::new();
            for v in variants {
                let nothing = v["destructor"] != true && v["glue"].as_array().is_some_and(Vec::is_empty);
                if let Some(t) = to(&v["tag"]) { let w = ways.entry(t).or_insert(true); *w &= nothing; }
            }
            let end = self.end(l.0);
            // (`match &mut self.weapon`: through the match's own reference.)
            let of = self.behind(&of).unwrap_or(of);
            self.empty_ways.extend(ways.into_iter().filter(|w| w.1).map(|(t, _)| ((end, (t as usize, 0)), of.clone())));
        }
    }

    /// What a reference without a name, made once, is to.
    fn behind(&self, of: &Place) -> Option<Place> {
        let (Some(Step::Deref), false) = (of.path.first(), self.is_named(of.local)) else { return None };
        let own = Place { local: of.local, path: Vec::new() };
        let mut made = self.deeds.values().filter(|d| d.iter().any(|d| d.act == Act::Write && d.place == own));
        let (Some(at), None) = (made.next(), made.next()) else { return None };
        let to = at.iter().find(|d| d.act == Act::Borrow)?.place.clone();
        Some(Place { local: to.local, path: [&to.path[..], &of.path[1..]].concat() })
    }

    /// `x.take()`, `mem::replace(&mut x, ..)`: what is in `x` then is a variant
    /// like `None`, or the replacement (which is told from another record).
    fn taken_out(&self, place: &Place, l: At) -> bool {
        let callee = self.blocks()[l.0]["callee"].as_str().unwrap_or("");
        (callee.ends_with("Option::<T>::take") || callee.ends_with("mem::replace")) && self.does(l).any(|d| d.act == Act::Borrow && !d.shared && d.place == *place)
    }

    /// Whichever way came to `l`, the value is a variant like `None`, which
    /// has nothing to drop.
    pub fn is_empty(&self, place: &Place, l: At) -> bool { self.empty(place, l, false) }
    /// Or on that way what was in it was moved out.
    pub fn is_empty_or_emptied(&self, place: &Place, l: At) -> bool { self.empty(place, l, true) }
    fn empty(&self, place: &Place, l: At, moved: bool) -> bool {
        let (mut seen, mut work) = (BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            let Some(from) = self.previous.get(&x) else { return false };
            for &a in from {
                if self.empty_ways.get(&(a, x)) == Some(place) || self.empty_writes.get(&a) == Some(place) || self.taken_out(place, a) { continue }
                if moved && matches!(self.after(&self.does(a).cloned().collect::<Vec<_>>(), place, Holds::All), Holds::Emptied(_)) { continue }
                if self.does(a).any(|d| (d.act == Act::Write || d.act == Act::Borrow && !d.shared) && d.place.meets(place)) { return false }
                if seen.insert(a) { work.push(a); }
            }
        }
        true
    }

    /// On some way to `l` a `match` has found such a variant.
    pub fn may_be_empty(&self, place: &Place, l: At) -> bool {
        let (mut seen, mut work) = (BTreeSet::from([l]), vec![l]);
        while let Some(x) = work.pop() {
            for &a in self.previous.get(&x).into_iter().flatten() {
                if self.empty_ways.get(&(a, x)) == Some(place) { return true }
                if self.does(a).any(|d| d.act == Act::Write && d.place.has(place)) { continue }
                if seen.insert(a) { work.push(a); }
            }
        }
        false
    }

    /// Everything an instruction does, also on one way out of it only.
    pub fn does(&self, l: At) -> impl Iterator<Item = &Deed> {
        let ways = self.next.get(&l).into_iter().flatten().filter_map(move |t| self.on_the_way.get(&(l, *t)));
        self.deeds.get(&l).into_iter().chain(ways).flatten()
    }

    pub fn instructions(&self) -> impl Iterator<Item = At> + '_ { self.next.keys().copied() }

    /// It makes a value of its own, as `a + b` does or a call.
    pub fn makes(&self, l: At) -> bool { self.computed.contains(&l) || self.is_call(l) }

    pub fn callee(&self, l: At) -> Option<&str> { self.is_call(l).then(|| self.blocks()[l.0]["callee"].as_str())? }

    pub fn is_call(&self, l: At) -> bool { self.end(l.0) == l && !self.blocks()[l.0]["callee"].is_null() }

    /// The first instructions of each way that ends without `return`: a call
    /// that never comes back.
    pub fn never_returns(&self, l: At) -> Option<&str> {
        (self.next.get(&l)?.is_empty()).then(|| self.blocks()[l.0]["callee"].as_str())?
    }

    fn after(&self, deeds: &[Deed], place: &Place, mut holds: Holds) -> Holds {
        for d in deeds {
            let part = place.has(&d.place) && *place != d.place;
            if !part && !d.place.has(place) { continue }
            let path = || d.place.path[place.path.len()..].to_vec();
            holds = match (d.act, part) {
                (Act::Move | Act::Drop | Act::Dead, false) => Holds::Nothing,
                (Act::Write, false) => Holds::All,
                // (What is moved from behind a pointer is moved out of a `Box`:
                // rustc lets nothing be moved out of a reference.)
                (Act::Move | Act::Drop, true) => match holds {
                    Holds::Nothing => Holds::Nothing,
                    Holds::All => self.without(place, BTreeSet::from([path()])),
                    Holds::Without(mut gone) | Holds::Emptied(mut gone) => { gone.insert(path()); self.without(place, gone) }
                },
                (Act::Write, true) => match holds {
                    Holds::Without(mut gone) | Holds::Emptied(mut gone) => {
                        gone.retain(|g| !g.starts_with(&path()));
                        if gone.is_empty() { Holds::All } else { self.without(place, gone) }
                    }
                    other => other,
                },
                _ => holds,
            };
        }
        holds
    }

    fn without(&self, place: &Place, gone: BTreeSet<Vec<Step>>) -> Holds {
        let variants: BTreeSet<usize> = gone.iter().filter_map(|g| match g.as_slice() { [Step::Variant(v), Step::Field(_)] => Some(*v), _ => None }).collect();
        let empty = variants.iter().any(|v| {
            let parts = gone.iter().filter(|g| matches!(g.as_slice(), [Step::Variant(w), Step::Field(_)] if w == v)).count();
            let ty = self.type_of(place.local);
            let one = place.path.is_empty() && (ty.starts_with("std::option::Option") || ty.starts_with("std::result::Result"));
            self.arity.get(&(place.clone(), *v)).copied().filter(|_| !one).unwrap_or(1) <= parts
        });
        if empty { Holds::Emptied(gone) } else { Holds::Without(gone) }
    }

    /// A `Box` owns what is behind it.
    pub fn owns_behind(&self, place: &Place, _path: &[Step]) -> bool {
        let ty = self.type_of(place.local);
        place.path.is_empty() && (ty.starts_with("std::boxed::Box") || ty.starts_with("alloc::boxed::Box"))
    }

    /// What `place` holds before each instruction and on each edge.
    pub fn follow(&self, place: &Place) -> Followed {
        let mut f = Followed::default();
        let start = if self.is_parameter(place.local) { Holds::All } else { Holds::Nothing };
        let mut work = vec![((0, 0), start)];
        while let Some((l, holds)) = work.pop() {
            if !self.next.contains_key(&l) || !f.before.entry(l).or_default().insert(holds.clone()) { continue }
            let after = self.after(self.deeds.get(&l).map_or(&[], Vec::as_slice), place, holds);
            f.after.entry(l).or_default().insert(after.clone());
            for &to in &self.next[&l] {
                let on = self.after(self.on_the_way.get(&(l, to)).map_or(&[], Vec::as_slice), place, after.clone());
                f.on.entry((l, to)).or_default().insert(on.clone());
                work.push((to, on));
            }
        }
        f
    }
}

/// What a place holds everywhere in a body.
#[derive(Default)]
pub struct Followed {
    pub before: BTreeMap<At, Ways>,
    pub after: BTreeMap<At, Ways>,
    pub on: BTreeMap<(At, At), Ways>,
}
