//! The grammar. Every sentence of the trial is made here, one form per
//! kind of event (`event`) or state (`state`).
use super::*;
use crate::facts::{table::Init, DropHow, EndProjection, Fact, FactBorrowKind, FactDest, LentKind, LoanInfo, LoanSource};
use rustc_middle::ty::TyKind;
use std::collections::BTreeSet;

/// How the event's place lies to the column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rel { Is, Part, Whole, Behind }

fn list(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}
fn article(noun: &str) -> String {
    let an = noun.starts_with(['A', 'E', 'I', 'O', 'a', 'e', 'i', 'o']) || noun == "H" || noun.starts_with("Rc") || noun.starts_with("Rw") || noun.starts_with("Rng");
    format!("{} {noun}", if an { "an" } else { "a" })
}
fn call(name: &str) -> Option<&str> { name.strip_suffix("()").filter(|n| !n.starts_with('<')) }
fn kind(k: FactBorrowKind) -> &'static str { if k == FactBorrowKind::Shared { "immutable" } else { "mutable" } }
fn adverb(k: FactBorrowKind) -> &'static str { if k == FactBorrowKind::Shared { "immutably" } else { "mutably" } }

impl<'a, 'tcx> Account<'a, 'tcx> {
    // ---- names -------------------------------------------------------

    /// A variable's name; with its line if another one has the same name.
    pub fn shown(&self, name: &str) -> String {
        let end = name.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(name.len());
        let (root, rest) = name.split_at(end);
        let sub = |c: char| ('₀'..='₉').contains(&c);
        // (The model numbers shadowing variables: `s`, `s₂`.)
        let base = |n: &str| n.trim_end_matches(sub).to_owned();
        let (root, rest) = match name.find(sub) {
            Some(i) if name[..i].chars().all(|c| c.is_alphanumeric() || c == '_') => {
                let j = name[i..].find(|c: char| !sub(c)).map_or(name.len(), |j| i + j);
                name.split_at(j)
            }
            _ => (root, rest),
        };
        let Some(var) = self.facts.vars.iter().find(|v| v.name == root) else { return name.to_owned() };
        let twin = self.facts.vars.iter().any(|v| v.name != root && base(&v.name) == base(root));
        let plain = format!("{}{rest}", base(root));
        match self.line(var.decl_line).filter(|_| twin) {
            Some(l) => format!("{plain} from L{l}"),
            None => plain,
        }
    }

    /// An event's place in words. `written` is the fact layer's label.
    fn place(&self, p: Option<&PlaceId>, written: &str, at: Location) -> String {
        if p.is_some_and(|p| p.projection.iter().any(|s| matches!(s, EndProjection::Downcast(_)))) {
            let root = p.and_then(|p| self.facts.bindings.locals.get(&p.local));
            return match root { Some(r) => format!("the value inside {}", self.shown(r)), None => "the value inside".into() };
        }
        if written.contains("[_]") || p.is_some_and(|p| p.projection.iter().any(|s| matches!(s, EndProjection::Index(_)))) {
            let root = written.split('[').next().unwrap_or(written);
            return self.element(root, at).unwrap_or_else(|| format!("an element of {}", self.shown(root)));
        }
        self.shown(written)
    }

    /// `xs[0]` or `xs[i]` as written, if the index is that simple.
    fn element(&self, root: &str, at: Location) -> Option<String> {
        let span = self.body.source_info(at).span;
        if span.from_expansion() { return None; }
        let s = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        let start = s.find(&format!("{root}["))?;
        let end = start + s[start..].find(']')? + 1;
        let index = &s[start + root.len() + 1..end - 1];
        let simple = !index.is_empty() && index.chars().all(|c| c.is_alphanumeric() || c == '_');
        (simple && s[end..].find('[') != Some(0) && s.matches(&format!("{root}[")).count() == 1).then(|| s[start..end].to_owned())
    }

    fn noun(&self, p: &PlaceId) -> Option<String> {
        let ty = self.ty(p)?;
        Some(match ty.kind() {
            TyKind::Ref(_, to, m) => match to.kind() {
                TyKind::Str if m.is_not() => "&str".into(),
                _ if m.is_mut() => "mutable reference".into(),
                _ => "immutable reference".into(),
            },
            TyKind::Adt(d, _) => self.tcx.item_name(d.did()).to_string(),
            TyKind::Closure(..) => "closure".into(),
            TyKind::Array(..) => "array".into(),
            TyKind::Tuple(f) if !f.is_empty() => "tuple".into(),
            TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) => ty.to_string(),
            _ => "value".into(),
        })
    }
    fn needs_drop(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| t.needs_drop(self.tcx, self.body.typing_env(self.tcx)))
    }
    fn generic(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| matches!(t.kind(), TyKind::Param(_) | TyKind::Alias(..)))
    }
    fn is_copy(&self, p: &PlaceId) -> bool {
        self.ty(p).is_some_and(|t| self.tcx.type_is_copy_modulo_regions(self.body.typing_env(self.tcx), t))
    }
    /// Its content can change behind an immutable reference (`Cell`, `RefCell`).
    fn cell(&self, p: &PlaceId) -> bool {
        !self.ty(p).is_some_and(|t| self.tcx.erase_and_anonymize_regions(t).is_freeze(self.tcx, self.body.typing_env(self.tcx)))
    }
    fn is_ref(&self, p: &PlaceId) -> bool { self.ty(p).is_some_and(|t| t.is_ref()) }
    fn thing(&self, p: &PlaceId) -> String {
        match self.noun(p) { Some(n) if n != "value" => n, _ => "value".into() }
    }

    // ---- loans -------------------------------------------------------

    pub fn loan(&self, id: usize) -> Option<&'a LoanInfo> {
        self.facts.loans.iter().find(|l| l.loan == id && matches!(l.source, LoanSource::Borrow | LoanSource::Temporary | LoanSource::Untracked))
    }
    /// The one row where every way ends the loan.
    fn end_row(&self, id: usize) -> Option<usize> {
        let rows: BTreeSet<usize> = self.events.iter()
            .filter(|e| matches!(e.ev.fact, Fact::BorrowEnd { loan, .. } if loan == id)).map(|e| e.row).collect();
        (rows.len() == 1).then(|| rows.into_iter().next()).flatten()
    }
    fn is_var(&self, name: &str) -> bool {
        let root = name.trim_start_matches(['*', '(']);
        self.facts.columns.iter().any(|c| c.name == name) ||
            self.facts.vars.iter().any(|v| root == v.name || root.strip_prefix(v.name.as_str()).is_some_and(|r| r.starts_with(['.', '['])))
    }
    /// Every variable whose value keeps the loan here.
    fn holders(&self, st: &State, id: usize, not: &str) -> Vec<String> {
        let mut out: Vec<String> = st.holds.iter().filter(|(n, l)| l.contains(&id) && n.as_str() != not)
            .map(|(n, _)| self.shown(n)).collect();
        if out.is_empty() {
            for l in st.lent.values().flatten().filter(|l| l.loan == id) {
                let n = if self.is_var(&l.holder) { self.shown(&l.holder) }
                    else if l.holder == "<iterator>" || l.iterator.is_some() { "the loop".into() }
                    else if let Some(c) = call(&l.holder) { c.to_owned() } else { continue };
                if n != not && !out.contains(&n) { out.push(n); }
            }
        }
        out
    }
    /// What else still borrows this column.
    fn still(&self, e: &Event<'_>, col: &str, not: usize) -> String {
        let Some(st) = self.after(e) else { return String::new() };
        let mut names: Vec<String> = vec![];
        for l in st.lent.get(col).into_iter().flatten().filter(|l| l.loan != not) {
            if self.loan(l.loan).is_some_and(|i| i.columns.iter().all(|c| self.is_ref(c))) { continue; }
            for h in self.holders(st, l.loan, col) { if !names.contains(&h) { names.push(h); } }
        }
        if names.is_empty() { String::new() } else { format!(" {} stays borrowed through {}.", self.shown(col), list(&names, "and")) }
    }
    /// What a reference may point to: the lenders of the loans it holds.
    fn targets(&self, st: Option<&State>, name: &str) -> Vec<(PlaceId, String)> {
        let Some(st) = st else { return vec![] };
        let ids = st.holds.get(name).into_iter().flatten();
        let mut out: Vec<(PlaceId, String)> = vec![];
        for l in ids.filter_map(|&i| self.loan(i)) {
            let (Some(p), Some(at)) = (l.lender_place.clone(), l.issue) else { continue };
            if l.source != LoanSource::Borrow || self.facts.column(&p).is_none() { continue; }
            if !out.iter().any(|(q, _)| *q == p) { let w = self.place(Some(&p), &l.lender, at); out.push((p, w)); }
        }
        out
    }
    /// The state the event starts from.
    pub fn before(&self, e: &Event<'_>) -> Option<&'a State> {
        let at = e.ev.occurrence.at;
        self.state_at(crate::facts::SegmentPoint::Before(at)).or_else(|| {
            let i = self.facts.rows.iter().position(|r| r.line == e.row)?;
            self.facts.rows[i].before.as_ref().or_else(|| self.facts.rows[..i].last().filter(|r| r.arms.is_empty()).map(|r| &r.after))
        })
    }
    /// A write through a reference: the variables it may change.
    pub fn written_through(&self, e: &Event<'_>) -> Option<(String, Vec<(PlaceId, String)>)> {
        let (Fact::Init { .. }, Some(p)) = (&e.ev.fact, &e.ev.place) else { return None };
        let base = PlaceId::local(p.local);
        let deref = p.projection.iter().position(|s| *s == EndProjection::Deref)?;
        let holder = PlaceId { local: p.local, projection: p.projection[..deref].to_vec() };
        if !self.is_ref(&holder) { return None; }
        let root = self.facts.bindings.locals.get(&base.local)?;
        let name = self.facts.column(&holder).map_or(root.as_str(), |c| c.name.as_str());
        Some((self.shown(name), self.targets(self.before(e), root)))
    }

    // ---- events ------------------------------------------------------

    pub fn rel(&self, column: &[PlaceId], p: &PlaceId) -> Option<Rel> {
        column.iter().find_map(|c| {
            if c == p { return Some(Rel::Is); }
            if c.contains(p) {
                let mut at = c.clone();
                for s in &p.projection[c.projection.len()..] {
                    if *s == EndProjection::Deref && self.is_ref(&at) { return Some(Rel::Behind); }
                    at.projection.push(s.clone());
                }
                return Some(Rel::Part);
            }
            p.contains(c).then_some(Rel::Whole)
        })
    }
    fn moved_on(&self, p: &PlaceId, before: (usize, usize, u8), row: usize) -> Option<usize> {
        let rows: BTreeSet<usize> = self.events.iter().filter(|e| matches!(e.ev.fact, Fact::Move { .. })
            && e.ev.place.as_ref().is_some_and(|q| q.contains(p)) && (e.row, e.order) < (row, before)).map(|e| e.row).collect();
        (rows.len() == 1).then(|| rows.into_iter().next()).flatten()
    }
    fn on(&self, row: Option<usize>) -> String {
        row.and_then(|r| self.line(r)).map_or(String::new(), |l| format!(" on L{l}"))
    }
    /// A replacement drop that belongs to this write.
    fn replaced(&self, e: &Event<'_>) -> Option<DropHow> {
        let p = e.ev.place.as_ref()?;
        self.events.iter().find_map(|d| match d.ev.fact {
            Fact::Drop { how, at_reassign: true, .. } if d.row == e.row && d.ev.place.as_ref() == Some(p) => Some(how),
            _ => None,
        })
    }

    /// The sentence for one event on one column, or nothing if another
    /// event's sentence already says it.
    pub fn event(&self, e: &Event<'_>, column: &[PlaceId], label: &str, rel: Rel) -> Option<String> {
        let place = e.ev.place.as_ref();
        let me = self.shown(label);
        if rel == Rel::Whole { return self.with_whole(e, column.first()?, &me); }
        match &e.ev.fact {
            Fact::Init { path, from, reassign, .. } => self.gets(e, place?, path, from, *reassign),
            Fact::Move { path, to, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, e.ev.occurrence.at);
                let (goes, last) = self.goes(e, to, &x);
                let whole = p.projection.is_empty();
                // The same statement gives it a new value (`x = f(x)`).
                let refilled = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { .. }) && i.ev.place.as_ref() == Some(p)
                    && i.row == e.row && i.order > e.order);
                let later = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. })
                    && i.ev.place.as_ref() == Some(p) && (i.row, i.order) > (e.row, e.order));
                let tail = if refilled || last { String::new() }
                    else if !whole && !matches!(rel, Rel::Is) || x.starts_with("the value inside") {
                        format!(" You can’t use {} as a whole after this.", self.root(p))
                    } else { format!(" You can’t use {x} after this{}.", if later { " until it gets a new value" } else { "" }) };
                Some(format!("{goes}{tail}"))
            }
            Fact::Copy { path, to, .. } => {
                let x = self.place(place, path, e.ev.occurrence.at);
                Some(match self.target(e, to) {
                    Some(t) if to != "<return>" => format!("{t} gets a copy of {x}."),
                    Some(_) => format!("The caller gets a copy of {x}."),
                    None => format!("This only reads {x}."),
                })
            }
            Fact::Borrow { loan, .. } => self.borrow(e, *loan),
            Fact::BorrowEnd { loan, holder, why, .. } => {
                let l = self.loan(*loan)?;
                if self.one_line(l) || why == "non-returning call" { return None; }
                let x = self.place(l.lender_place.as_ref(), &l.lender, l.issue?);
                let end = format!("the {} borrow of {x} ends here", kind(l.kind));
                let lender = l.lender_place.as_ref().and_then(|p| self.facts.column(p)).map_or("", |c| c.name.as_str());
                let still = self.still(e, lender, *loan);
                let h = if self.is_var(holder) { self.shown(holder) } else {
                    if holder == "<iterator>" { return Some(format!("The loop is over, so {end}.{still}")); }
                    return Some(format!("The {} borrow of {x} ends here.{still}", kind(l.kind)));
                };
                let new = self.events.iter().any(|i| i.row == e.row && i.ev.occurrence.at == e.ev.occurrence.at
                    && matches!(&i.ev.fact, Fact::Init { path, reassign: true, .. } if self.shown(path).split('.').next() == h.split('.').next()));
                let because = if new || why == "holder overwritten" { format!("{h} gets a new value") }
                    else if why.ends_with(" dropped") { format!("{h} is dropped") }
                    else if why.ends_with("out of scope") { format!("{h} goes out of scope") }
                    else { format!("{h} isn’t used after this") };
                Some(format!("{because}, so {end}.{still}"))
            }
            // Said by the loan's end, or by the state of the line.
            Fact::HoldEnd { holder, .. } => (self.is_var(holder) && column.iter().any(|c| self.is_ref(c)) && self.shown(holder) == me)
                .then(|| format!("{me} isn’t used after this.")),
            Fact::Repoint { .. } => None,
            Fact::Drop { at_reassign: true, .. } => None,
            Fact::Drop { path, how, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, e.ev.occurrence.at);
                let t = self.thing(p);
                Some(match how {
                    DropHow::Drops if self.generic(p) => format!("{x} goes out of scope. If its value needs a drop, it is dropped here."),
                    DropHow::Drops if t == "closure" => format!("{x} goes out of scope, and what it owns is dropped."),
                    DropHow::Drops => format!("{x} goes out of scope and its {t} is dropped."),
                    DropHow::DropsIfInit => format!("{x} goes out of scope. If it still has its value, that is dropped here."),
                    DropHow::DropsRest => {
                        let (gone, rest) = self.parts(e, p);
                        match (gone.is_empty(), rest.is_empty()) {
                            (false, false) => format!("{x} goes out of scope. {} moved out before, so only {} {} dropped.", list(&gone, "and"), list(&rest, "and"), if rest.len() == 1 { "is" } else { "are" }),
                            _ => format!("{x} goes out of scope. What is left of it is dropped."),
                        }
                    }
                    DropHow::NothingToDrop => self.empty_end(&x, p, e),
                })
            }
            Fact::ScopeEnd { path, .. } => {
                let p = place?;
                let x = self.place(Some(p), path, e.ev.occurrence.at);
                let gone = !self.is_copy(p) && self.before(e).and_then(|s| s.state.get(path)).is_some_and(|s| *s == Init::Moved);
                Some(if gone { self.empty_end(&x, p, e) } else { format!("{x} goes out of scope.") })
            }
            Fact::TempDrop { place, .. } => {
                let t = self.thing(place);
                Some(if t == "value" { "The temporary value is dropped here.".into() } else { format!("The temporary {t} is dropped here.") })
            }
        }
    }

    fn root(&self, p: &PlaceId) -> String {
        self.facts.bindings.locals.get(&p.local).map_or("it".into(), |n| self.shown(n))
    }
    fn empty_end(&self, x: &str, p: &PlaceId, e: &Event<'_>) -> String {
        match self.moved_on(p, e.order, e.row) {
            Some(r) => format!("{x} goes out of scope. Its value moved out{}, so nothing is dropped here.", self.on(Some(r))),
            None => format!("{x} goes out of scope. It has no value left, so nothing is dropped here."),
        }
    }
    /// The field columns of `p` that are gone and that are left.
    fn parts(&self, e: &Event<'_>, p: &PlaceId) -> (Vec<String>, Vec<String>) {
        let mut gone = vec![]; let mut rest = vec![];
        let Some(st) = self.before(e) else { return (gone, rest) };
        for c in self.facts.columns.iter().filter(|c| p.contains(&c.place) && c.place.projection.len() == p.projection.len() + 1 && c.needs_drop) {
            match st.state.get(&c.name) {
                Some(Init::Moved) => gone.push(self.shown(&c.name)),
                Some(Init::Own) => rest.push(self.shown(&c.name)),
                _ => return (vec![], vec![]),
            }
        }
        (gone, rest)
    }

    /// A field's column where the whole value is acted on.
    fn with_whole(&self, e: &Event<'_>, c: &PlaceId, me: &str) -> Option<String> {
        let p = e.ev.place.as_ref()?;
        let whole = self.facts.column(p).map_or_else(|| self.root(p), |c| self.shown(&c.name));
        match &e.ev.fact {
            Fact::Init { reassign, .. } => Some(format!("{me} gets {} value as part of {whole}.", if *reassign { "a new" } else { "its" })),
            Fact::Move { to, .. } => {
                let (goes, _) = self.goes(e, to, &whole);
                Some(format!("{goes} {me} goes with it."))
            }
            Fact::Copy { .. } => None,
            Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } => {
                let l = self.loan(*loan)?;
                if self.one_line(l) && matches!(e.ev.fact, Fact::BorrowEnd { .. }) { return None; }
                self.event(e, std::slice::from_ref(p), self.facts.column(p).map_or("", |c| &c.name), Rel::Is)
            }
            Fact::Drop { at_reassign: false, how, .. } => {
                let st = self.before(e).and_then(|s| s.state.get(&self.facts.column(c)?.name)).copied();
                Some(match (st, how) {
                    (Some(Init::Moved), _) => format!("{whole} goes out of scope. {me} moved out{} before, so it isn’t dropped here.", self.on(self.moved_on(c, e.order, e.row))),
                    (Some(Init::Own), DropHow::Drops | DropHow::DropsRest) if self.needs_drop(c) => format!("{whole} goes out of scope and {me} is dropped with it."),
                    _ => format!("{me} goes out of scope with {whole}."),
                })
            }
            Fact::ScopeEnd { .. } => Some(format!("{me} goes out of scope with {whole}.")),
            _ => None,
        }
    }

    /// Where a value goes, if every way on gets it there.
    fn target(&self, e: &Event<'_>, to: &str) -> Option<String> {
        let at = e.ev.occurrence.at;
        match e.ev.dest.as_ref() {
            Some(FactDest::Call(c)) => self.reaches_always(at, &[*c]).then(|| call(to).map(str::to_owned)).flatten(),
            Some(FactDest::Place(p) | FactDest::ClosurePlace(p)) if self.is_var(to) => {
                let sites: Vec<Location> = self.events.iter().filter(|i| matches!(i.ev.fact, Fact::Init { .. })
                    && i.ev.place.as_ref().is_some_and(|q| q.contains(p) || p.contains(q))).map(|i| i.ev.occurrence.at).collect();
                self.reaches_always(at, &sites).then(|| self.shown(to))
            }
            Some(FactDest::Return) => Some("the caller".into()),
            _ => None,
        }
    }
    /// "x moves to y." The flag: nothing about x is left to say.
    fn goes(&self, e: &Event<'_>, to: &str, x: &str) -> (String, bool) {
        if to == "<return>" { return (format!("{x} moves to the caller."), true); }
        if let Some(FactDest::ClosurePlace(_)) = e.ev.dest {
            if let Some(t) = self.target(e, to) { return (format!("{x} moves into the closure {t}."), false); }
        }
        if let Some(FactDest::ClosureCall(_)) = e.ev.dest { return (format!("{x} moves into the closure."), false); }
        let Some(t) = self.target(e, to) else {
            let part = !matches!(e.ev.dest, Some(FactDest::Scrutinee(_)));
            return (if part { format!("{x} moves out here, into a value that is being built.") } else { format!("The match takes the value of {x}.") }, false);
        };
        if call(to).is_none() { return (format!("{x} moves to {t}."), false); }
        if t == *x { return (format!("Calling {x} uses it up, so you can call it only once."), true); }
        if self.drops_argument(e) {
            let what = e.ev.place.as_ref().map_or("value".into(), |p| self.thing(p));
            return (format!("{x} moves into drop, and its {what} is dropped here."), false);
        }
        (format!("{x} moves into {t}."), false)
    }
    fn drops_argument(&self, e: &Event<'_>) -> bool {
        let Some(FactDest::Call(at)) = e.ev.dest else { return false };
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &self.body[at.block].terminator().kind else { return false };
        func.const_fn_def().is_some_and(|(d, _)| self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop, d))
    }

    /// A borrow a call takes and gives back on the same row.
    fn one_line(&self, l: &LoanInfo) -> bool {
        l.direct_holders.is_empty() && l.via_call.is_empty() && l.holders.is_empty() && self.end_row(l.loan) == Some(self.issue_row(l))
    }
    fn issue_row(&self, l: &LoanInfo) -> usize {
        self.events.iter().find(|e| matches!(e.ev.fact, Fact::Borrow { loan, .. } if loan == l.loan)).map_or(l.line, |e| e.row)
    }
    fn until(&self, l: &LoanInfo, h: &str, from: usize) -> String {
        match self.end_row(l.loan).filter(|r| *r > from).and_then(|r| self.line(r)) {
            Some(n) => format!(" until L{n}, while {h} is used"),
            None => format!(" while {h} is used"),
        }
    }
    fn borrow(&self, e: &Event<'_>, id: usize) -> Option<String> {
        let l = self.loan(id)?;
        let Fact::Borrow { holder, .. } = &e.ev.fact else { return None };
        let x = self.place(l.lender_place.as_ref().or(e.ev.place.as_ref()), &l.lender, e.ev.occurrence.at);
        let how = adverb(l.kind);
        if self.facts.returned_operand_loans.contains(&id) || matches!(e.ev.dest, Some(FactDest::Return)) {
            return Some(format!("The caller gets back {} reference into {x}, so {} stays borrowed while the result is used.",
                if l.kind == FactBorrowKind::Shared { "an immutable" } else { "a mutable" }, x.trim_start_matches('*')));
        }
        let keeper = l.via_call.iter().chain(&l.direct_holders).chain(&l.holders).filter_map(|p| self.facts.column(p))
            .map(|c| self.shown(&c.name)).next();
        let by = call(holder);
        Some(match (by, keeper) {
            (Some(f), Some(h)) if f != h => format!("{f} borrows {x} {how}, and {h} keeps this borrow: {x} stays borrowed{}.", self.until(l, &h, e.row)),
            (_, Some(h)) => {
                let closure = l.holders.iter().chain(&l.direct_holders).any(|p| self.noun(p).as_deref() == Some("closure"));
                format!("{}{h} borrows {x} {how}. {x} stays borrowed{}.", if closure { "The closure " } else { "" }, self.until(l, &h, e.row))
            }
            (Some(f), None) if self.one_line(l) => {
                let col = l.lender_place.as_ref().and_then(|p| self.facts.column(p)).map_or("", |c| c.name.as_str());
                format!("{f} borrows {x} {how}, only on this line.{}", self.still(e, col, id))
            }
            (Some(f), None) => format!("{f} borrows {x} {how}."),
            (None, None) if self.one_line(l) => format!("This line borrows {x} {how}."),
            (None, None) => format!("{x} is borrowed {how} from here on."),
        })
    }

    /// A place gets a value.
    fn gets(&self, e: &Event<'_>, p: &PlaceId, path: &str, from: &str, reassign: bool) -> Option<String> {
        let at = e.ev.occurrence.at;
        if let Some((r, to)) = self.written_through(e) {
            let names: Vec<String> = to.into_iter().map(|(_, w)| w).collect();
            let what = if names.is_empty() { self.place(Some(p), path, at) } else { list(&names, "or") };
            return Some(format!("This line changes {what} through {r}."));
        }
        let x = self.place(Some(p), path, at);
        let noun = self.noun(p);
        let t = noun.clone().unwrap_or("value".into());
        let owns = self.needs_drop(p);
        if reassign {
            if self.is_ref(p) {
                let to: Vec<String> = self.targets(self.after(e), path).into_iter().map(|(_, w)| w).collect();
                return Some(if to.is_empty() { format!("{x} gets a new reference.") } else { format!("{x} now points to {}.", list(&to, "or")) });
            }
            if !owns { return Some(format!("This line changes {x}.")); }
            let new = if t == "value" { "a new value".into() } else { format!("a new {t}") };
            let old = match self.replaced(e) {
                Some(DropHow::Drops) => "The old one is dropped.".to_owned(),
                Some(DropHow::DropsIfInit) => "If it still had its old one, that is dropped.".into(),
                Some(DropHow::DropsRest) => "What was left of the old one is dropped.".into(),
                _ => match self.moved_on(p, e.order, e.row) {
                    Some(r) if r != e.row => format!("The old one moved out{}, so there is nothing to drop.", self.on(Some(r))),
                    _ => "It had no value left, so nothing is dropped.".into(),
                },
            };
            return Some(format!("{x} gets {new}. {old}"));
        }
        if let Some(lent) = from.strip_prefix('&') {
            // The borrow itself tells it on both columns.
            if self.events.iter().any(|b| b.row == e.row && matches!(&b.ev.fact, Fact::Borrow { .. }) && b.ev.occurrence.at == at) { return None; }
            let m = lent.strip_prefix("mut ");
            return Some(format!("{x} now holds {}.", article(&if m.is_some() { "mutable reference" } else { "immutable reference" }.to_owned())));
        }
        // What the new value keeps borrowed.
        let st = self.after(e);
        let mut keeps: Vec<String> = vec![];
        if let Some(st) = st.filter(|_| p.projection.is_empty()) {
            keeps = self.targets(Some(st), path).into_iter().map(|(_, w)| w).collect();
        }
        let kept = |who: &str| if keeps.is_empty() { String::new() } else {
            format!(" It borrows {}, so {} {} borrowed while {who} is used.", list(&keeps, "and"), if keeps.len() == 1 { "that" } else { "they" }, if keeps.len() == 1 { "stays" } else { "stay" }) };
        let verb = if owns { "owns" } else { "holds" };
        if let Some(f) = call(from) {
            return Some(format!("{x} gets the {t} that {f} returns.{}", kept(&x)));
        }
        if self.is_var(from) {
            let y = self.shown(from);
            let moved = self.events.iter().any(|m| m.row == e.row && matches!(&m.ev.fact, Fact::Move { path, .. } if path == from));
            return Some(if moved { format!("{x} gets the {t} from {y}.") } else { format!("{x} gets a copy of {y}.") });
        }
        if t == "closure" {
            let caught: Vec<String> = self.facts.closure_capture_list.get(p).into_iter().flatten().map(|(n, how)|
                if how.contains("value") { format!("owns {}", self.shown(n)) } else if how.contains("mut") || how.contains("unique") { format!("borrows {} mutably", self.shown(n)) }
                else { format!("borrows {} immutably", self.shown(n)) }).collect();
            return Some(if caught.is_empty() { format!("{x} now holds a closure. Its body runs only when {x} is called.") }
                else { format!("{x} now holds a closure that {}. Its body runs only when {x} is called.", list(&caught, "and")) });
        }
        let new = if t == "value" { "a value".into() } else { article(&t) };
        Some(format!("{x} now {verb} {new}.{}", kept(&x)))
    }

    /// A parameter where the function starts.
    pub fn parameter(&self, p: &PlaceId, label: &str) -> String {
        let x = self.shown(label);
        let t = self.thing(p);
        let who = if self.facts.kind == crate::facts::BodyKind::Closure { "The closure’s caller" } else { "The caller" };
        if self.is_ref(p) { format!("{who} passes {} as {x}.", article(&t)) }
        else if self.needs_drop(p) { format!("{who} moves {} into {x}. {x} owns it now.", article(&t)) }
        else { format!("{who} passes {} as {x}.", article(&t)) }
    }

    // ---- states ------------------------------------------------------

    pub fn state(&self, st: &State, p: &PlaceId, col: &str, row: usize) -> Option<String> {
        let x = self.shown(col);
        let t = self.thing(p);
        let mutable = self.body.local_decls[p.local].mutability.is_mut();
        let here = (row, (usize::MAX, usize::MAX, u8::MAX));
        match st.state.get(col)? {
            Init::Own => {}
            Init::Unassigned => return Some(format!("{x} has no value yet.")),
            Init::Moved => {
                let later = self.events.iter().any(|i| matches!(i.ev.fact, Fact::Init { reassign: true, .. }) && i.ev.place.as_ref() == Some(p) && i.row > row);
                return Some(format!("{x}’s value moved out{}. You can’t use {x}{}.", self.on(self.moved_on(p, here.1, here.0)),
                    if later { " until it gets a new value" } else { "" }));
            }
            Init::Maybe => return Some(format!("{x} has a value on only some of the ways here, so you can’t use it.")),
            Init::Partly => {
                let gone = st.parts.get(col).map(|q| q.moved.iter().chain(&q.maybe).map(|s| if s.contains(" as ") { format!("the value inside {x}") } else { self.shown(s) }).collect::<BTreeSet<_>>());
                let gone: Vec<String> = gone.into_iter().flatten().collect();
                let some = st.parts.get(col).is_some_and(|q| q.moved.is_empty());
                let left: Vec<String> = self.facts.columns.iter().filter(|c| p.contains(&c.place) && c.place.projection.len() == p.projection.len() + 1)
                    .filter(|c| st.state.get(&c.name) == Some(&Init::Own) && st.lent.get(&c.name).is_none_or(Vec::is_empty)).map(|c| self.shown(&c.name)).collect();
                let why = if gone.is_empty() { format!("Part of {x} moved out") } else { format!("{} {}moved out", list(&gone, "and"), if some { "may have " } else { "" }) };
                let rest = if left.is_empty() { String::new() } else { format!(" You can still use {}.", list(&left, "and")) };
                return Some(format!("{why}, so you can’t use {x} as a whole.{rest}"));
            }
            Init::Departed => return None,
        }
        let lent: Vec<_> = st.lent.get(col).into_iter().flatten().filter(|l| self.loan(l.loan).is_some()).collect();
        let reference = self.is_ref(p);
        let strong: Vec<_> = lent.iter().filter(|l| l.kind.is_exclusive()).copied().collect();
        let use_ = if strong.is_empty() { &lent } else { &strong };
        if !use_.is_empty() && !(reference && strong.is_empty()) {
            let mut who: Vec<String> = vec![]; let mut what: Vec<String> = vec![]; let mut ends = BTreeSet::new();
            for l in use_ {
                let info = self.loan(l.loan)?;
                for h in self.holders(st, l.loan, col) { if !who.contains(&h) { who.push(h); } }
                let w = self.place(info.lender_place.as_ref(), &info.lender, info.issue?);
                if !what.contains(&w) { what.push(w); }
                ends.insert(self.end_row(l.loan).filter(|r| *r > row));
            }
            let through = if who.is_empty() { String::new() } else { format!(" by {}", list(&who, "and")) };
            let until = match (ends.len(), ends.first().copied().flatten().and_then(|r| self.line(r))) {
                (1, Some(n)) => format!("Until L{n}, "),
                _ if who.is_empty() => "Until that borrow ends, ".into(),
                _ => format!("While {} {} used, ", list(&who, "or"), if who.len() == 1 { "is" } else { "are" }),
            };
            let whole = what.iter().any(|w| *w == x) || use_.iter().any(|l| self.loan(l.loan).is_some_and(|i| i.lender_place.as_ref().is_some_and(|q| q.contains(p))));
            let subject = if whole { x.clone() } else { list(&what, "and") };
            let are = if whole || what.len() == 1 { "is" } else { "are" };
            if use_.iter().all(|l| l.kind == LentKind::Reserved) { return None; }
            let limits = if !strong.is_empty() {
                if reference { format!("you can’t use {x}") } else if whole { format!("you can’t use {x}") } else { format!("you can’t use {} or {x} as a whole", list(&what, "or")) }
            } else if self.cell(p) { format!("you can’t move {x} or assign to it") }
                else if self.is_copy(p) { format!("you can read {x} but not change it") }
                else { format!("you can read {x} but not change or move it") };
            return Some(format!("{subject} {are} borrowed {}{through}. {until}{limits}.", if strong.is_empty() { "immutably" } else { "mutably" }));
        }
        if reference {
            let to: Vec<String> = self.targets(Some(st), col).into_iter().map(|(_, w)| w).collect();
            let word = self.noun(p)?;
            if !st.live_references.contains(col) && !st.read_references.contains(col) && st.holds.get(col).is_none_or(Vec::is_empty)
                && self.events.iter().any(|e| (e.row, e.order) > (0, (0, 0, 0)) && e.row <= row && matches!(&e.ev.fact, Fact::BorrowEnd { holder, .. } | Fact::HoldEnd { holder, .. } if holder == col)) {
                return Some(format!("{x} isn’t used any more."));
            }
            return Some(if to.is_empty() { format!("{x} holds {}.", article(&word)) } else { format!("{x} is {} to {}.", article(&word), list(&to, "or")) });
        }
        let verb = if self.needs_drop(p) { "owns" } else { "holds" };
        let what = if t == "value" { if self.needs_drop(p) { "its value".into() } else { "a value".into() } } else { article(&t) };
        let whole = p.projection.is_empty();
        let mut keeps: Vec<String> = vec![];
        if whole { keeps = self.targets(Some(st), col).into_iter().map(|(_, w)| w).collect(); }
        if !keeps.is_empty() { return Some(format!("{x} {verb} {what} that borrows {}.", list(&keeps, "and"))); }
        let behind = p.projection.contains(&EndProjection::Deref);
        Some(if mutable && !behind { format!("{x} {verb} {what}. You can read and change it.") }
            else if behind { format!("{x} {verb} {what}.") }
            else { format!("{x} {verb} {what}. You can read it but not change it: {} isn’t mut.", self.root(p)) })
    }
}
