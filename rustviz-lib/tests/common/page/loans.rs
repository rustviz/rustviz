//! Recover the issuing sites from the marks, separately for each
//! visit. The set of possible lifetime predecessors is larger. A
//! proposed use may require a loan through an edge on another arm.
use super::*;

mod edits;
mod elements;
mod extension;
pub(super) use extension::Arms;
pub(super) mod paired;
mod returns;

type Token = [usize; 3];
pub(super) type Inputs<'a> = BTreeMap<(&'a str, u32), Vec<Supply<'a>>>;
type Headers<'a> = BTreeMap<&'a str, (usize, &'a str, Token, bool, bool, bool)>;

pub(super) type Suppliers<'a> = BTreeMap<(&'a str, u32), BTreeMap<usize, Supply<'a>>>;

#[derive(Clone, Copy)]
pub(super) struct Supply<'a> {
    pub at: usize,
    pub from: &'a str,
    pub issue: Option<Token>,
}

// A single input arrow can also describe the delivery of a
// reference result to an enclosing call. Recover the latter by
// its linked occurrence on this visit, even on a crowded row.
pub(super) fn passed_inputs<'a>(
    group: Node<'a, '_>,
    source: &Source<'_>,
    receivers: &BTreeMap<(Token, u32), (&'a str, &'a str)>,
    inputs: &mut BTreeMap<(&'a str, u32), Vec<Supply<'a>>>,
) {
    if receivers.is_empty() {
        return;
    }
    for arrow in group.children().filter(|m| {
        m.attribute("data-rv-kind") == Some("arrow")
            && m.attribute("data-rv-event") == Some("borrow")
    }) {
        let text = arrow.attribute("data-tooltip-text").unwrap();
        let Some((_, tail)) = text.split_once(" is passed to ") else {
            continue;
        };
        let inner = arrow.attribute("data-rv-to").unwrap();
        let d = caption(arrow, source);
        let shaft = arrow
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        let at = track(shaft).max().unwrap();
        for visit in visits(arrow) {
            for link in d.pieces.iter().skip(2) {
                let Some(&(outer, name)) = receivers.get(&(link[0], visit)) else {
                    continue;
                };
                if tail
                    .strip_prefix(name)
                    .is_some_and(|s| s.starts_with([',', '.']))
                {
                    assert_ne!(inner, outer);
                    inputs.entry((outer, visit)).or_default().push(Supply {
                        at,
                        from: inner,
                        issue: None,
                    });
                    break;
                }
            }
        }
    }
}

// A function symbol can give its result to another function. A
// named reference can also be copied, without such a delivery.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Argument {
    Name(usize),
    Loan(Token, usize),
    Nested,
}
impl Argument {
    fn issue(self) -> Option<(Token, usize)> {
        if let Self::Loan(site, track) = self {
            Some((site, track))
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct Results<'a> {
    pub mutable: BTreeMap<Token, BTreeMap<u32, BTreeSet<(Token, &'a str)>>>,
    pub(super) reborrowed: BTreeSet<Token>,
    pub(super) stored: BTreeSet<Token>,
    pub slices: BTreeSet<&'a str>,
    pub via_string: BTreeSet<Token>,
    pub optional: BTreeSet<Token>,
    pub origins: BTreeMap<&'a str, Token>,
    pub(super) elements: BTreeMap<&'a str, (Token, &'a str)>,
    pub calls: BTreeMap<Token, (&'a str, Option<String>)>,
    // A result can keep more than one argument alive.
    pub(super) required: BTreeSet<(&'a str, u32, &'a str, Argument)>,
}

impl<'a> Results<'a> {
    pub fn link(&mut self, function: &'a str, site: Token, name: &'a str, owners: Option<String>) {
        assert!(self.origins.insert(function, site).is_none());
        assert!(self.calls.insert(site, (name, owners)).is_none());
    }

    // Follow just the inputs marked on this return. A nested result
    // must be given to this call on the same visit. Stop at names.
    pub fn inputs(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        pointers: &BTreeSet<&str>,
        containers: &BTreeSet<&str>,
        inputs: &Inputs<'a>,
    ) {
        let mut released = BTreeMap::new();
        for arrow in group
            .children()
            .filter(|m| m.attribute("data-rv-event") == Some("end_borrow"))
        {
            let d = caption(arrow, source);
            let shaft = arrow
                .children()
                .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
                .unwrap();
            for visit in visits(arrow) {
                for part in d.pieces.iter().skip(1) {
                    released.insert((part[0], visit), track(shaft).max().unwrap());
                }
            }
        }
        let mut given = BTreeMap::<(Token, u32), Vec<_>>::new();
        let mut results = Vec::new();
        for mark in group.children() {
            if mark.attribute("data-rv-kind") != Some("arrow") {
                continue;
            }
            let from = mark.attribute("data-rv-var").unwrap();
            match mark.attribute("data-rv-event") {
                Some("borrow" | "copy" | "slice") => {}
                Some("move")
                    if self.origins.contains_key(from)
                        || containers.contains(from)
                        || from.starts_with(['d', 'f']) => {}
                _ => continue,
            }
            let borrow = mark.attribute("data-rv-event") == Some("borrow");
            let nested = from.starts_with('f')
                && mark
                    .attribute("data-rv-to")
                    .is_some_and(|to| to.starts_with('f'))
                && mark
                    .attribute("data-tooltip-text")
                    .unwrap()
                    .contains(" is passed to ");
            if nested {
                let to = mark.attribute("data-rv-to-label").unwrap();
                assert!(!borrow);
                assert!(mark
                    .attribute("data-tooltip-text")
                    .unwrap()
                    .contains(&format!(" is passed to {to}.")));
            }
            let projected = self.elements.contains_key(from);
            let returned = !projected && (nested || self.origins.contains_key(from));
            // A delivery can instead carry the required address inside
            // a value. Follow the published inputs to this value, up to
            // the point where it was passed on this visit.
            let stored = !borrow
                && !returned
                && !projected
                && !pointers.contains(from)
                && (containers.contains(from) || from.starts_with(['d', 'f']));
            if !borrow && !returned && !projected && !pointers.contains(from) && !stored {
                continue;
            }
            let d = caption(mark, source);
            let site = d.pieces[0][0];
            if nested
                || mark
                    .attribute("data-rv-to")
                    .is_some_and(|to| to.starts_with('f'))
            {
                let input = if nested || projected {
                    Argument::Nested
                } else if borrow {
                    Argument::Loan(site, supply_track(mark))
                } else {
                    Argument::Name(supply_track(mark))
                };
                let head = d.pieces[1][0];
                for visit in visits(mark) {
                    given
                        .entry((head, visit))
                        .or_default()
                        .push((from, site, input, stored));
                }
            }
            if returned {
                results.push((mark, from, d));
            }
        }
        for (mark, function, d) in results {
            let target = usize::from(mark.attribute("data-rv-to") != Some("caller"));
            dates::arguments::check(source, &d.pieces[0], &d.pieces[1 + target..]);
            for visit in visits(mark) {
                let Some(arguments) = given.get(&(d.pieces[0][0], visit)) else {
                    continue;
                };
                let mut end = 0;
                for part in &d.pieces[1 + target..] {
                    if self.mutable.contains_key(&d.pieces[0][0]) {
                        assert!(end <= source.bytes(part[0]).start, "out of order inputs");
                        end = source.bytes(*part.last().unwrap()).end;
                    }
                    let mut matches = arguments.iter().filter(|(_, [row, a, b], _, _)| {
                        part.iter()
                            .any(|[n, start, end]| row == n && start <= a && b <= end)
                    });
                    // String literals have no variable or local borrow.
                    if let Some(&(from, site, input, stored)) = matches.next() {
                        assert!(matches.next().is_none(), "two inputs at {site:?}");
                        if stored {
                            self.stored.insert(d.pieces[0][0]);
                            let Argument::Name(at) = input else {
                                unreachable!()
                            };
                            product(
                                inputs,
                                &self.elements,
                                from,
                                Some((visit, at)),
                                |edge, token| {
                                    if released.get(&(token, visit)).is_none_or(|&end| end >= at) {
                                        self.required.insert((
                                            function,
                                            visit,
                                            edge.from,
                                            Argument::Loan(token, edge.at),
                                        ));
                                    }
                                },
                            );
                        } else {
                            self.required.insert((function, visit, from, input));
                        }
                    }
                }
            }
        }
    }
}

// Match a compact bracket label to its public source spans. A
// comment or a longer expression still has its own complete link.
pub(super) fn indexed<'a>(source: &Source<'_>, call: &'a str, sites: &[Token]) -> &'a str {
    let (base, key) = call.split_once('[').expect("missing bracket");
    assert!(!base.is_empty() && key.ends_with(']'));
    let raw = sites.iter().map(|s| source.token(*s)).collect::<String>();
    assert!(raw.starts_with('[') && raw.ends_with(']'));
    if raw
        .chars()
        .all(|c| c.is_whitespace() || c.is_alphanumeric() || "_#.[]()+-*".contains(c))
    {
        let compact: String = raw.split_whitespace().collect();
        let short = if compact.chars().count() <= 40 {
            &compact
        } else {
            "[…]"
        };
        assert_eq!(call, format!("{base}{short}"));
    }
    base
}

pub(super) fn using(source: &Source<'_>, call: &str, site: Token) -> String {
    if source.token(site).starts_with('[') {
        assert!(call.contains('[') && call.ends_with(']'));
        " Using".to_owned()
    } else {
        format!(" By {call}’s signature, using")
    }
}

pub(super) struct Loans<'a> {
    pub returns: Results<'a>,
    pub arms: Arms,
    pub issues: BTreeMap<&'a str, Vec<Token>>,
    pub exclusive: BTreeSet<Token>,
    pub suppliers: Suppliers<'a>,
    pub inputs: Inputs<'a>,
    pub containers: BTreeSet<&'a str>,
    pub types: BTreeMap<&'a str, String>,
}

// A reason can be stated once for several loans, or in several
// clauses with different degrees of certainty for a single loan.
// Keep *pairs*, since two issues can have the same first obstacle.
#[derive(Default)]
struct Conflict {
    actions: BTreeSet<Action>,
    pairs: Vec<Pair>,
    line: Option<usize>,
    // A call can borrow the same place twice on a single visit.
    // Its first obstruction can cite just one of those occurrences.
    inputs: Vec<Bytes>,
    exclusive_inputs: BTreeSet<usize>,
}

#[derive(PartialEq, Eq)]
struct Pair {
    issue: Bytes,
    exclusive: bool,
    site: Bytes,
}

// A single source action can give *different* errors according
// to which issue rustc reports. Retain the action until we know
// which arrow the secondary label belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Move,
    Assign,
    Update,
    Read,
    Shared,
    Mutable,
    End,
}

// Read the entire subject, including a final “and” and a
// possible “what … points to” for each term. The verb (possibly
// supplied by a previous clause) applies to every name here.
fn predicate<'a>(mut text: &'a str, owner: &str) -> (bool, std::borrow::Cow<'a, str>) {
    let mut found = false;
    let mut plural = false;
    loop {
        let word = |s: &'a str| s.split_at(s.find([' ', ',']).unwrap_or(s.len()));
        let (mut name, mut tail) = word(text);
        if matches!(name, "What" | "what") {
            if let Some(rest) = tail.strip_prefix(' ') {
                let (pointer, after) = word(rest);
                if let Some(more) = after.strip_prefix(" points to") {
                    name = pointer;
                    tail = more;
                }
            }
        }
        found |= name == owner;
        if let Some(next) = [", and ", " and ", ", "]
            .into_iter()
            .find_map(|s| tail.strip_prefix(s))
        {
            text = next;
            plural = true;
            continue;
        }
        if let Some(verb) = tail.strip_prefix(" were ") {
            assert!(plural);
            return (found, format!(" was {verb}").into());
        }
        assert!(!plural || !tail.starts_with(" was ") && !tail.starts_with(" may have "));
        return (found, tail.into());
    }
}

impl Conflict {
    fn past(&mut self, sentence: &str, owner: &str, mutable: bool) {
        let verbs = [
            (" moved on L", " moved on L", Action::Move),
            (
                " was reassigned on L",
                " been reassigned on L",
                Action::Assign,
            ),
            (
                " was borrowed mutably on L",
                " been borrowed mutably on L",
                Action::Mutable,
            ),
            (
                " went out of scope on L",
                " gone out of scope on L",
                Action::End,
            ),
            (" was updated on L", " been updated on L", Action::Update),
            (" was read on L", " been read on L", Action::Read),
            (
                " was borrowed immutably on L",
                " been borrowed immutably on L",
                Action::Shared,
            ),
            (
                " was borrowed immutably by the call that ended on L",
                " been borrowed immutably by the call that ended on L",
                Action::Shared,
            ),
        ];
        for text in sentence.split(". ") {
            if text.contains(&format!(
                " borrowed {owner} mutably once its arguments were ready, on L"
            )) {
                assert!(!mutable);
                self.actions.insert(Action::Mutable);
            }
            // Conjuncts divide at dates, never at the comma between
            // an activation and its date. Disjunctions within a single
            // reason are read together.
            let mut rest = text.split_once(", so ").map_or(text, |(p, _)| p);
            // A missing installation has no date. The following
            // conflict supplies its own subject and verb.
            if let Some((_, conflicts)) = rest.split_once(" may have no value yet, and ") {
                rest = conflicts;
            }
            let mut prior = None;
            while !rest.is_empty() {
                // An alternative can have a new subject or just a
                // new verb after an activation. Only a new subject
                // takes another "may have".
                let boundary = rest.match_indices(" on L").find_map(|(n, _)| {
                    let tail = rest[n + 5..].trim_start_matches(|c: char| c.is_ascii_digit());
                    let before = &rest[..rest.len() - tail.len()];
                    if let Some(next) = tail.strip_prefix(", or ") {
                        let (who, _) = next.split_once(" may have ")?;
                        return (!who.contains(',') && !who.contains(" on L"))
                            .then_some((before, next));
                    }
                    if !rest.contains(" and ") {
                        return None;
                    }
                    [", and ", ", ", " and "].into_iter().find_map(|delim| {
                        tail.strip_prefix(delim)
                            .map(|next| (&rest[..rest.len() - tail.len()], next))
                    })
                });
                let (phrase, next) = boundary.unwrap_or((rest, ""));
                let (subject, phrase) = predicate(phrase, owner);
                let possible = phrase.contains(" may have ");
                let mut last = None;
                for (certain, alternative, action) in verbs {
                    if phrase.contains(if possible { alternative } else { certain }) {
                        if subject {
                            self.actions.insert(action);
                        }
                        if !possible {
                            last = Some(action)
                        }
                    }
                }
                let check = phrase.contains(" checked for a mutable borrow when ");
                if subject && check {
                    assert!(!mutable);
                    assert!(phrase.contains(" started on L"));
                    self.actions.insert(Action::Mutable);
                }
                if subject && phrase.contains("’s arguments were ready, on L") {
                    assert!(!mutable);
                    assert!(phrase.contains(if possible {
                        " been borrowed mutably once "
                    } else {
                        " was borrowed mutably once "
                    }));
                    self.actions.insert(Action::Mutable);
                }
                // "May have" starts a new clause even when a certain
                // action shares its conclusion. It has its own verb.
                if let Some(inherited) = prior.filter(|_| !possible) {
                    if last.is_none() && !check && !phrase.contains("’s arguments were ready, on L")
                    {
                        if subject {
                            assert!(phrase.starts_with(" on L"));
                            self.actions.insert(inherited);
                        }
                        last = Some(inherited);
                    }
                }
                prior = last;
                rest = next;
            }
        }
    }
}

// For each issuing token keep its actual visits. Only when the
// receipt comes from a call do we also record the issuing arrow's
// track, to distinguish concurrent inputs to that result.
type Actual = BTreeMap<usize, BTreeMap<u32, Option<usize>>>;

pub(super) struct Question<'a> {
    loans: &'a Loans<'a>,
    headers: &'a Headers<'a>,
    spelling: &'a str,
    pub read: bool,
    pub exclusive: bool,
    fixed: bool,
    through: Option<bool>,
    // Source and kind from the issuing arrows. The final answer
    // about readability cannot tell us which kind obstructs a use.
    pub active: Vec<(Bytes, bool)>,
    pub active_mut: bool,
    pub active_shared: bool,
    // A move on another leg can accompany either a loan or
    // a missing installation. Check both causes separately.
    spent: Vec<Bytes>,
    transfer: Option<Bytes>,
    invalid: Vec<Conflict>,
    moved_holder: bool,
    pub may_be_empty: bool,
    pub may_have_moved: bool,
    // A rejected use can impose additional constraints even if
    // checking initialization already fails.
    path: Vec<Bytes>,
    // Excluded from the evidence for a past loss. Only an
    // additional diagnostic on the edited program may use one.
    demanded: Vec<Bytes>,
    actual: Actual,
    extension: bool,
    self_conflict: Option<Bytes>,
    annotation: Option<(Bytes, &'a str)>,
}

#[derive(Default)]
struct Origins<'a> {
    path: Vec<Bytes>,
    actual: Actual,
    heads: BTreeSet<Token>,
    owners: BTreeSet<&'a str>,
    calls: BTreeSet<Token>,
    elements: BTreeSet<(Token, &'a str)>,
}

impl Origins<'_> {
    fn record(&mut self, visit: u32, site: Bytes, track: Option<usize>) {
        let visits = self.actual.entry(site.start).or_default();
        if let Some(old) = visits.insert(visit, track) {
            assert_eq!(old, track);
        }
        if !self.path.contains(&site) {
            self.path.push(site);
        }
    }
}

impl Question<'_> {
    pub fn lost_borrow(&self) -> bool {
        !self.invalid.is_empty() || self.self_conflict.is_some()
    }

    pub fn moved(&self) -> bool {
        self.moved_holder
    }
}

fn product<'a>(
    inputs: &Inputs<'a>,
    elements: &BTreeMap<&'a str, (Token, &'a str)>,
    slot: &'a str,
    actual: Option<(u32, usize)>,
    mut record: impl FnMut(Supply<'a>, Token),
) {
    let mut seen = BTreeSet::new();
    let mut pending = vec![slot];
    while let Some(dst) = pending.pop() {
        if !seen.insert(dst) {
            continue;
        }
        for (&(to, visit), edges) in inputs {
            if to != dst {
                continue;
            }
            for edge in edges {
                if actual.is_some_and(|(v, at)| visit != v || edge.at > at) {
                    continue;
                }
                if let Some(site) = edge.issue.filter(|_| !elements.contains_key(dst)) {
                    record(*edge, site);
                }
                pending.push(edge.from);
            }
        }
    }
}

impl<'a> Loans<'a> {
    fn actual(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        visits: impl Iterator<Item = u32>,
        headers: &Headers<'_>,
        at: usize,
    ) -> Origins<'a> {
        let mut result = Origins::default();
        for visit in visits {
            let mut seen = BTreeSet::new();
            let mut holder = slot;
            let mut head = None;
            let mut through_result = false;
            // A receipt can start a chain of transfers on the
            // same track. A self-assignment must read the receipt
            // strictly above it. No receipt can *finish* a chain
            // with another installation in the same place.
            let mut until = at;
            while let Some((
                &y,
                &Supply {
                    at,
                    from,
                    issue: origin,
                },
            )) = self
                .suppliers
                .get(&(holder, visit))
                .and_then(|all| all.range(..=until).next_back())
            {
                assert!(seen.insert((holder, y)), "cycle within one visit");
                assert!(at <= y);
                until = if from == holder { at - 1 } else { at };
                if !headers.contains_key(from) {
                    assert!(origin.is_none());
                    if let Some(&copy) = self.returns.elements.get(from) {
                        result.elements.insert(copy);
                    } else if let Some(&call) = self.returns.origins.get(from) {
                        result.calls.insert(call);
                        through_result = true;
                        // Mark only the required inputs seen along this
                        // result's own supplying edges on this visit.
                        self.predecessors(
                            source,
                            from,
                            headers,
                            Some((visit, until)),
                            |site, y| {
                                result.record(visit, site, Some(y));
                            },
                        );
                    }
                }
                if let Some(issue) = origin {
                    let site = source.bytes(issue);
                    if through_result {
                        // A mutable result has a supplying edge back to
                        // its input too. The result walk above must have
                        // found this same issue at this same track.
                        assert_eq!(result.actual[&site.start][&visit], Some(at));
                    } else {
                        head.get_or_insert(issue);
                        result.record(visit, site, None);
                    }
                }
                holder = from;
            }
            if let Some(at) = head {
                result.heads.insert(at);
                // The input loan remains a requirement. On a mixed
                // arrival the address itself is identified by the call.
                if !through_result && headers.contains_key(holder) {
                    result.owners.insert(holder);
                }
            }
        }
        result
    }

    // Collections and tuples retain contributions, including later
    // insertions. A copy out of a list takes the element's origins
    // without inheriting the loan used to read the list.
    fn product_sites(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        actual: Option<(u32, usize)>,
        mut record: impl FnMut(Bytes, usize),
    ) {
        product(
            &self.inputs,
            &self.returns.elements,
            slot,
            actual,
            |edge, token| record(source.bytes(token), edge.at),
        );
    }

    fn possible(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        headers: &Headers<'_>,
        path: &mut Vec<Bytes>,
    ) {
        self.predecessors(source, slot, headers, None, |site, _| {
            if !path.contains(&site) {
                path.push(site);
            }
        });
    }

    // For a concrete result follow the values actually supplied at
    // the input tracks, including the earlier value in p = f(p).
    // A hypothetical later use can also be constrained by *other*
    // assignments and other visits, so it uses the entire graph.
    fn predecessors(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        headers: &Headers<'_>,
        actual: Option<(u32, usize)>,
        mut record: impl FnMut(Bytes, usize),
    ) {
        let mut seen = BTreeSet::new();
        let mut stack = vec![(slot, actual)];
        while let Some((destination, at)) = stack.pop() {
            if !seen.insert((destination, at)) {
                continue;
            }
            let mut follow = |from, issue, prior| {
                if let Some((site, track)) = issue {
                    record(source.bytes(site), track);
                }
                // A ground value has no earlier reference whose lifetime can reach here.
                if headers.get(from).is_none_or(|h| h.3) {
                    stack.push((from, prior));
                }
            };
            for (&(to, v), supplies) in &self.suppliers {
                if to != destination {
                    continue;
                }
                if let Some((visit, until)) = at {
                    if visit != v {
                        continue;
                    }
                    if let Some((_, s)) = supplies.range(..=until).next_back() {
                        let y = if to == s.from { s.at - 1 } else { s.at };
                        follow(s.from, s.issue.map(|t| (t, s.at)), Some((visit, y)));
                    }
                } else {
                    for s in supplies.values() {
                        follow(s.from, s.issue.map(|t| (t, s.at)), None);
                    }
                }
            }
            for &(to, v, from, input) in &self.returns.required {
                if to != destination || at.is_some_and(|(visit, _)| visit != v) {
                    continue;
                }
                let prior = at.map(|(visit, until)| {
                    let y = match input {
                        Argument::Loan(_, y) | Argument::Name(y) => {
                            // If the function gives its result to the
                            // same name on this track, its input was
                            // evaluated before that installation.
                            if self
                                .suppliers
                                .get(&(from, v))
                                .and_then(|all| all.get(&y))
                                .is_some_and(|s| s.from == to)
                            {
                                y - 1
                            } else {
                                y
                            }
                        }
                        Argument::Nested => until,
                    };
                    (visit, y)
                });
                follow(from, input.issue(), prior);
            }
        }
    }

    pub fn ask<'b>(
        &'b self,
        source: &Source<'_>,
        mark: Node<'_, '_>,
        headers: &'b Headers<'b>,
        slot: &'a str,
        spelling: &'b str,
        other: Option<Token>,
        details: &Details,
        transfer: Option<Bytes>,
        visits: impl Iterator<Item = u32>,
    ) -> Question<'b> {
        let &(_, name, token, reference, pointer, fixed) = &headers[slot];
        let item = &details.items[0];
        let sentence = item.text.as_str();
        let branching = mark.has_attribute("data-rv-ways");
        let visits: Vec<_> = visits.collect();
        let (read, exclusive) = match mark.attribute("data-rv-state").unwrap() {
            "full_privilege" => (true, true),
            "partial_privilege" => (true, false),
            "hidden" => {
                assert!(other.is_some());
                (false, false)
            }
            "full_privilege_uninit" => (false, false),
            s => panic!("unknown line state {s}"),
        };
        let kept = |how: &str| {
            let targets = [name.to_owned(), format!("what {name} points to")];
            targets.iter().any(|target| {
                ["keep", "keeps"]
                    .iter()
                    .any(|verb| sentence.contains(&format!(" {verb} {target} borrowed {how}")))
            })
        };
        let target = if pointer {
            format!("what {name} points to")
        } else {
            name.to_owned()
        };
        let possible_result = sentence.contains(&format!(" may keep {target} borrowed mutably"));
        let effect = if possible_result { "may keep" } else { "keeps" };
        let via_pointer =
            sentence.contains(&format!(" {effect} what {name} points to borrowed mutably"));
        let requires_result = (sentence.contains("’s signature, using ")
            || sentence.contains("Using ")
                && sentence.contains(" from ")
                && sentence.contains("] "))
            && (via_pointer || sentence.contains(&format!(" {effect} {name} borrowed mutably")));
        if requires_result {
            let via = details.pieces[2 + usize::from(other.is_some())][0];
            let (call, _) = &self.returns.calls[&via];
            let holder = details.pieces[1 + usize::from(other.is_some())][0];
            let (&binding, _) = headers
                .iter()
                .find(|(_, h)| h.2 == holder && h.3)
                .expect("missing recipient of the result");
            assert_eq!(headers[slot].1, name);
            assert_eq!(via_pointer, pointer);
            let at = track(mark.first_element_child().unwrap()).next().unwrap();
            // The strength of an input survives even if the result
            // is shared. Walk the incoming transfers through earlier
            // receipts, using the actual loan at each input track.
            let visits_with_input = visits
                .iter()
                .filter(|&&v| {
                    let current = self.actual(source, binding, std::iter::once(v), headers, at);
                    current.calls.contains(&via)
                        && self.issues[slot].iter().any(|issue| {
                            self.exclusive.contains(issue)
                                && current.path.contains(&source.bytes(*issue))
                        })
                })
                .count();
            assert_ne!(
                visits_with_input, 0,
                "missing chain to {name} in {sentence}"
            );
            assert!(
                !possible_result || visits_with_input < visits.len(),
                "{sentence}"
            );
            if source.token(via).starts_with('[') {
                assert!(sentence.contains(&format!(" from {call} {effect} ")));
            } else {
                assert!(sentence.contains(&format!("By {call}’s signature, using ")));
            }
        }
        // “was borrowed ... by the call” explains a past conflict.
        // Only a present holder needs an issue on this column.
        let present = |claim: &str| {
            sentence.match_indices(claim).any(|(at, _)| {
                if claim.ends_with(" by ") && sentence[at + claim.len()..].starts_with("the call ")
                {
                    return false;
                }
                [" is", " may be", " is still", " may still be"]
                    .iter()
                    .any(|verb| sentence[..at].ends_with(verb))
            })
        };
        let active_mut = kept("mutably")
            || present(" borrowed mutably by ")
            || present(" borrowed mutably through ")
            || present(" borrowed mutably for ");
        let active_shared = kept("immutably")
            || present(" borrowed immutably by ")
            || present(" borrowed immutably for ");
        let reserved = sentence.contains(" has reserved a mutable borrow of ");
        let mut active = Vec::new();
        if active_shared || reserved || active_mut {
            assert!(details.pieces.len() >= 2);
            let conditional = possible_result
                || sentence.contains(" may be borrowed ")
                || sentence.contains(" may still be borrowed ")
                || sentence.contains(". Otherwise, ");
            if conditional {
                assert!(visits.len() >= 2);
            }
            if sentence.contains(". Otherwise, ") {
                assert_eq!(visits.len(), 2);
                assert!(active_shared && !active_mut);
            }
            for &p in &self.issues[slot] {
                if !conditional || details.pieces.contains(&vec![p]) {
                    active.push((source.bytes(p), self.exclusive.contains(&p)));
                }
            }
            assert!(!active.is_empty(), "{sentence}");
        }
        let at = track(mark.first_element_child().unwrap()).next().unwrap();
        let mut origins = self.actual(source, slot, visits.iter().copied(), headers, at);
        let may_be_empty = sentence.starts_with(&format!("{name} may have no value yet"));
        if may_be_empty {
            assert!(visits.len() >= 2 && !read && !exclusive);
        }
        let may_have_moved = sentence.split(". ").any(|s| {
            // The old fixture groups a possible move with a
            // definite move followed by a possible replacement.
            s.starts_with(&format!("{name} moved on L"))
                && s.contains(" and may not have a new value")
                || s.starts_with(&format!("{name} may have moved on L"))
                || s.starts_with(&format!(
                    "{name} may have no value yet or may have moved on L"
                ))
        });
        let moved = may_have_moved
            || sentence
                .split(". ")
                .any(|s| s.starts_with(&format!("{name} moved on L")));
        let container = self.containers.contains(slot);
        let moved_holder = (pointer || container) && moved;
        let trace_inputs = container
            || !origins.elements.is_empty()
            || (reference && sentence.contains(" borrowed across the "));
        if trace_inputs {
            // All displayed operands leading to a name on an arrival,
            // up to the selected break. A later conflicting use may
            // reach further back than the currently installed value.
            for &visit in &visits {
                self.product_sites(source, slot, Some((visit, at)), |site, y| {
                    if !origins
                        .actual
                        .get(&site.start)
                        .is_some_and(|m| m.contains_key(&visit))
                    {
                        origins.record(visit, site, Some(y));
                    }
                });
            }
        }
        let mut path = origins.path;
        let mut spent = vec![];
        let promised = sentence.contains("the lifetime of the result");
        assert_eq!(
            promised,
            sentence.contains("active through the return"),
            "{sentence}"
        );
        let output = promised.then(|| {
            assert!(pointer && !active.is_empty(), "{sentence}");
            let expected = dates::result_type(source, token);
            let found = item
                .pieces
                .iter()
                .filter(|&&n| {
                    let span = &details.pieces[n - 1];
                    source.bytes(span[0]).start == expected.start
                        && source.bytes(*span.last().unwrap()).end == expected.end
                })
                .copied()
                .collect::<Vec<_>>();
            assert_eq!(
                found.len(),
                1,
                "missing or repeated result type in {sentence}"
            );
            assert!(
                item.pieces.iter().any(|&n| {
                    let site = details.pieces[n - 1][0];
                    self.issues[slot].contains(&site)
                }),
                "a result lifetime needs a source loan"
            );
            found[0]
        });
        // Use item indices so a second first conflict can name
        // the *same* issue again. The ranges themselves are unique.
        let links: Vec<_> = item
            .pieces
            .iter()
            .filter_map(|&n| {
                let pieces = &details.pieces[n - 1];
                if pieces.len() > 1
                    && output != Some(n)
                    && !self.returns.calls.contains_key(&pieces[0])
                {
                    if mark.parent_element().unwrap().children().any(|m| {
                        m.attribute("data-rv-kind") == Some("leg")
                            && caption(m, source).pieces.as_slice() == std::slice::from_ref(pieces)
                    }) {
                        assert!(!active.is_empty() && branching);
                        return None;
                    }
                    let base = dates::indexed_base(source, pieces);
                    let mut inputs = self.issues.iter().filter_map(|(&binding, issues)| {
                        issues
                            .iter()
                            .find(|&&site| {
                                let b = source.bytes(site);
                                base.start <= b.start
                                    && b.end <= base.end
                                    && !self.exclusive.contains(&site)
                                    && details.pieces.iter().any(|p| p.as_slice() == [site])
                            })
                            .map(|&site| (binding, site))
                    });
                    let (input, site) = inputs.next().expect("missing subscript receiver");
                    assert!(inputs.next().is_none());
                    if input == slot {
                        assert!(active_shared && active.contains(&(source.bytes(site), false)));
                    } else {
                        // On the owner's line the cited index still
                        // depends on a pointer to this earlier loan.
                        assert!(active_mut && headers[input].4);
                        let reaches = |&v| {
                            // Read the receiver at the arrow into the
                            // brackets. A key can reassign this pointer.
                            let Some(start) = self
                                .inputs
                                .iter()
                                .filter(|((_, visit), _)| *visit == v)
                                .flat_map(|(_, inputs)| inputs)
                                .find(|s| s.from == input && s.issue == Some(site) && s.at <= at)
                                .map(|s| s.at)
                            else {
                                return false;
                            };
                            let protects = |date| {
                                let origin =
                                    self.actual(source, input, std::iter::once(v), headers, date);
                                active
                                    .iter()
                                    .any(|(issue, mutable)| *mutable && origin.path.contains(issue))
                            };
                            if sentence.contains(" borrowed mutably for ") {
                                // A lifetime-only requirement cites the later
                                // borrowing use too. Require the installation
                                // in this very pointer before the gap.
                                return self.suppliers.get(&(input, v)).is_some_and(|s| {
                                    s.range((
                                        std::ops::Bound::Excluded(start),
                                        std::ops::Bound::Included(at),
                                    ))
                                    .any(|(&date, supply)| {
                                        supply.issue.is_some_and(|issue| {
                                            self.exclusive.contains(&issue)
                                                && details.pieces.contains(&vec![issue])
                                        }) && protects(date)
                                    })
                                });
                            }
                            protects(start)
                        };
                        assert!(
                            visits.iter().any(reaches),
                            "no loan through receiver in {sentence}"
                        );
                    }
                }
                Some(pieces[0])
            })
            .collect();
        assert_eq!(links[0], token);
        let premises = &links[1 + usize::from(other.is_some())..];
        let extension = [
            "would make ",
            "would conflict with ",
            "here would keep ",
            "here would also keep ",
            "here could also keep ",
        ]
        .iter()
        .any(|suffix| sentence.contains(&format!("Using {name} {suffix}")));
        let mut self_conflict = None;
        let mut invalid = BTreeMap::<Token, Conflict>::new();
        let issuer = |owner: Token, site: Token| {
            headers.iter().find_map(|(s, (_, label, declaration, ..))| {
                (*declaration == owner && self.issues.get(s).is_some_and(|u| u.contains(&site)))
                    .then_some(*label)
            })
        };
        if let Some(why) = sentence.strip_prefix(&format!("Using {name} here would keep ")) {
            let [owner, site, obstruction] = premises else {
                panic!("missing lifetime evidence in {sentence}")
            };
            let who = issuer(*owner, *site).expect("no loan stored in this value");
            let (what, obstacle) = why.split_once(" borrowed across the ").unwrap();
            assert!(what == who || what == format!("what {who} points to"));
            let (event, date) = obstacle.split_once(" on L").unwrap();
            assert!(date.starts_with(&format!("{}.", obstruction[0])));
            let mutable = self.exclusive.contains(site);
            let action = match event {
                "move" => Action::Move,
                "assignment" => Action::Assign,
                "end of its scope" => Action::End,
                "read" if mutable => Action::Read,
                "immutable borrow" if mutable => Action::Shared,
                "mutable borrow"
                | "reservation of a mutable borrow"
                | "start of the mutable borrow"
                | "check for a mutable borrow" => Action::Mutable,
                "update" => Action::Update,
                _ => panic!("unexpected conflict in {sentence}"),
            };
            let issued = source.bytes(*site);
            let c = invalid.entry(*owner).or_default();
            c.actions.insert(action);
            c.line = Some(obstruction[0]);
            if !path.contains(&issued) {
                path.push(issued.clone());
            }
            c.pairs.push(Pair {
                issue: issued,
                exclusive: mutable,
                site: source.bytes(*obstruction),
            });
        } else if extension {
            assert!(reference && !read);
            if !branching {
                assert!(self.suppliers.values().any(|s| s.len() > 1));
            }
            let [owner, site, rest @ ..] = premises else {
                panic!("missing extension links")
            };
            let place = issuer(*owner, *site).expect("extension without a loan");
            let mutable = self.exclusive.contains(site);
            self.possible(source, slot, headers, &mut path);
            let issued = source.bytes(*site);
            assert!(path.contains(&issued), "unrelated issue: {sentence}");
            if let Some((action, line)) = self
                .arms
                .read_example(source, mark, sentence, name, place, *site, mutable, rest)
            {
                let c = invalid.entry(*owner).or_default();
                c.actions.insert(action);
                c.line = Some(line);
                c.pairs.push(Pair {
                    issue: issued,
                    exclusive: mutable,
                    site: source.bytes(rest[0]),
                });
            } else {
                assert!(mutable && *owner == token);
                self_conflict = Some(issued);
            }
        } else if (reference || container) && !read {
            // A common call, then the other required issues, precede
            // complete triples of declaration, issue and first loss.
            let mut proof = premises;
            let mut call_site = None;
            let mut other_inputs = BTreeSet::new();
            let old = !fixed && other.is_none();
            // At a join one arm can supply a new address while a
            // current borrow blocks use on the other. A link to
            // that producer alone says nothing about a past loss.
            let restricted = active_mut && !sentence.contains(", so you can’t use ");
            if let Some((&site, (call, kept))) = proof
                .first()
                .and_then(|site| self.returns.calls.get_key_value(site))
                .filter(|(site, _)| !restricted || !origins.calls.contains(*site))
            {
                assert!(
                    origins.calls.contains(&site),
                    "unrelated call in {sentence}"
                );
                let owners = kept.as_deref().expect("a result loss needs an owner");
                let what = if old { "that value" } else { name };
                let prefix = using(source, call, site);
                // Recover the whole explanation from the delivery,
                // including the boundaries between sets of owners.
                let owners = owners
                    .replace(" borrowed and also keeps ", " borrowed and also keep ")
                    .replace(
                        " borrowed and may also keep ",
                        " borrowed and might also keep ",
                    );
                let qualifier = if self.returns.optional.contains(&site) {
                    " on some paths"
                } else {
                    ""
                };
                assert!(
                    sentence.contains(&format!(
                        ".{prefix} {what} would keep {owners} borrowed{qualifier}."
                    )),
                    "{sentence}"
                );
                call_site = Some(site);
                proof = &proof[1..];
                while let [issue, second, ..] = proof {
                    if issuer(*issue, *second).is_some() {
                        break;
                    }
                    assert!(
                        self.issues.values().any(|all| all.contains(issue)),
                        "missing required input of {call}"
                    );
                    assert!(other_inputs.insert(*issue));
                    assert!(
                        path.contains(&source.bytes(*issue)),
                        "unrelated required input: {sentence}"
                    );
                    proof = &proof[1..];
                }
            } else {
                assert!(!sentence.contains(" would keep "), "{sentence}");
            }
            let mut obstructed = BTreeSet::new();
            for triple in proof.chunks_exact(3) {
                let [owner, site, obstruction] = triple else {
                    unreachable!()
                };
                let Some(label) = issuer(*owner, *site) else {
                    break;
                };
                let mutable = self.exclusive.contains(site);
                let mut claims = Conflict::default();
                claims.past(sentence, label, mutable);
                if claims.actions.is_empty() {
                    break;
                }
                obstructed.insert(*site);
                if !branching {
                    if let Some((start, tail)) =
                        sentence.split_once(" mutably once its arguments were ready, on L")
                    {
                        let (method, _) = start.split_once(" borrowed ").unwrap();
                        let (row, _) = tail.split_once(',').unwrap();
                        let at: usize = row.parse().unwrap();
                        assert!(obstruction[0] < at && at <= number(mark, "data-rv-line"));
                        assert_eq!(
                            method.strip_suffix("()").unwrap_or(method),
                            source.token(*obstruction)
                        );
                        assert!(claims.actions.contains(&Action::Mutable));
                    }
                    if claims.actions.contains(&Action::Assign)
                        && sentence.contains(" was reassigned on L")
                    {
                        assert!(sentence.contains(&format!(
                            " was reassigned on L{},",
                            super::dates::completion(source, source.bytes(*obstruction).start)
                        )));
                    }
                }
                let issued = source.bytes(*site);
                assert!(path.contains(&issued), "unrelated issue: {sentence}");
                let c = invalid.entry(*owner).or_default();
                c.actions.extend(claims.actions);
                let pair = Pair {
                    issue: issued,
                    exclusive: mutable,
                    site: source.bytes(*obstruction),
                };
                assert!(!c.pairs.contains(&pair));
                if !branching {
                    c.line = super::dates::number_in(sentence);
                }
                c.pairs.push(pair);
            }
            if let Some(call) = call_site {
                assert!(!obstructed.is_empty(), "{sentence}");
                if let Some(inputs) = self.returns.chosen(call, &visits) {
                    // The same input can have different first conflicts
                    // on different visits. Each pair above must be unique.
                    // Only inputs without such a pair precede the triples.
                    let expected: BTreeSet<_> = inputs.keys().copied().collect();
                    assert!(!expected.is_disjoint(&obstructed), "{sentence}");
                    assert_eq!(other_inputs, &expected - &obstructed, "{sentence}");
                }
            }
            if !invalid.is_empty() {
                let suffix = match (old, call_site) {
                    (false, _) => "",
                    (true, Some(_)) => "’s old value",
                    (true, None) => " until you assign it a new value",
                };
                let (_, denial) = sentence
                    .split_once(", so you can’t use ")
                    .expect("missing refusal");
                let (subject, _) = denial.split_once([',', '.']).unwrap();
                assert_eq!(subject, format!("{name}{suffix}"));
                if !branching {
                    assert_eq!(proof.len(), 3);
                }
            }
            for c in invalid.values() {
                // A pair identifies one action. Several pairs may
                // contribute the same verb to a joined sentence.
                assert!(c.actions.len() <= c.pairs.len(), "{sentence}");
                if !branching {
                    assert_eq!((c.pairs.len(), c.actions.len()), (1, 1));
                }
            }
        }
        if !invalid.is_empty() {
            assert!(!read && !exclusive);
        }
        if moved {
            assert!(!read && !exclusive);
            if branching {
                let mut latest = 0;
                let mut claims = vec![];
                for &site in premises.iter().rev() {
                    if self.issues.get(slot).is_some_and(|all| all.contains(&site))
                        || source.token(site).trim_start_matches("r#")
                            != spelling.trim_start_matches("r#")
                    {
                        break;
                    }
                    claims.push(site);
                }
                assert!(!claims.is_empty(), "{sentence}");
                if sentence.contains(". Otherwise, ") {
                    assert_eq!(claims.len(), 1);
                    assert_eq!(active.len(), 1);
                    assert_eq!(details.pieces.len(), 5);
                    self.arms.opposite(source, mark, name, claims[0], sentence);
                }
                for site in claims.into_iter().rev() {
                    assert!(site[0] >= latest && site[0] <= number(mark, "data-rv-line"));
                    latest = site[0];
                    if may_be_empty || (!reference && !active.is_empty()) {
                        spent.push(source.bytes(site));
                    }
                }
                assert!(sentence.contains(&format!("L{latest}")));
            } else if moved_holder {
                assert_eq!(details.pieces.len(), 1);
                assert!(sentence.contains(&format!(", so you can’t use {name}")));
            }
        }
        if !active.is_empty() && other.is_none() {
            assert_eq!(
                read,
                !active_mut && !moved && !may_be_empty && invalid.is_empty() && !extension,
                "{sentence}"
            );
            assert!(!exclusive);
        }
        let article = if pointer { "a mutable" } else { "an immutable" };
        let kind = if pointer { "mutable" } else { "immutable" };
        let object = sentence.starts_with(&format!("{name} is {article} reference to "))
            || sentence.starts_with(&format!("{name} is the {kind} reference that "))
            || sentence.starts_with(&format!(
                "{name} is {article} reborrow of the reference that "
            ))
            || (!pointer
                && sentence.starts_with(&format!("{name} is a slice of the String that ")));
        let write = sentence.ends_with(&format!("You can read or write through {name}."));
        let reborrow = sentence.contains(" reborrow of the reference returned by ");
        let received = sentence.contains(" holds an immutable reference to ")
            || sentence.contains(" holds the immutable reference returned by ")
            || sentence.contains(" holds the mutable reference returned by ")
            || sentence.contains(" holds a slice of the String that ")
            || sentence.contains(" holds a slice of the String at ");
        if let Some(list) = sentence
            .strip_prefix(&format!(
                "{name} holds an immutable reference copied out of "
            ))
            .or_else(|| {
                sentence.strip_prefix(&format!("{name} holds an immutable reference from "))
            })
            .or_else(|| sentence.strip_prefix(&format!("{name} holds a string slice from ")))
            .and_then(|s| s.strip_suffix('.'))
        {
            assert!(reference && !pointer && other.is_none() && !premises.is_empty());
            let mut owners = Vec::new();
            let mut keys = origins.elements;
            for &k in premises {
                if let Some(&(_, owner)) = keys.iter().find(|(site, _)| *site == k) {
                    keys.remove(&(k, owner));
                    if !owners.contains(&owner) {
                        owners.push(owner);
                    }
                } else {
                    // Multiple transfers may also link the names
                    // through which the selected elements arrived.
                    assert!(
                        headers
                            .values()
                            .any(|(_, _, binding, reference, ..)| *binding == k && *reference),
                        "{sentence}"
                    );
                }
            }
            assert!(keys.is_empty(), "missing brackets for {sentence}");
            let names = match owners.as_slice() {
                [] => panic!("no list supplying {name}"),
                [one] => one.to_string(),
                [a, b] => format!("{a} or {b}"),
                [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
            };
            assert_eq!(list, names, "{sentence}");
            assert!(origins.calls.is_empty() && origins.heads.is_empty());
        } else if reborrow || received {
            assert!(reference && other.is_none() && !premises.is_empty());
            assert_eq!(
                origins.calls,
                premises.iter().copied().collect(),
                "{sentence}"
            );
            for origin in premises {
                let call = self.returns.calls[origin].0;
                let expected = if reborrow {
                    let inputs = self.returns.chosen(*origin, &visits).unwrap();
                    if self.returns.reborrowed.contains(origin) {
                        assert!(!pointer && path.len() >= inputs.len());
                    } else {
                        assert!(path.len() > inputs.len());
                    }
                    assert!(inputs
                        .keys()
                        .all(|&site| path.contains(&source.bytes(site))));
                    if !branching && inputs.values().all(|b| !headers[b].3) {
                        let base = &path[path.len() - inputs.len()..];
                        assert!(inputs
                            .keys()
                            .all(|&site| base.contains(&source.bytes(site))));
                    }
                    if pointer {
                        format!("{name} holds a mutable reborrow of the reference returned by {call}. You can read or write through {name}.")
                    } else {
                        format!("{name} holds an immutable reborrow of the reference returned by {call}.")
                    }
                } else if let Some(inputs) = self.returns.chosen(*origin, &visits) {
                    assert!(
                        pointer
                            && inputs
                                .keys()
                                .all(|&site| path.contains(&source.bytes(site)))
                    );
                    if !branching && inputs.values().all(|b| !headers[b].3) {
                        assert_eq!(path.len(), inputs.len());
                    }
                    format!("{name} holds the mutable reference returned by {call}. You can read or write through {name}.")
                } else if self.returns.slices.contains(slot)
                    && self.returns.via_string.contains(origin)
                {
                    if source.token(*origin).starts_with('[') {
                        format!("{name} holds a slice of the String at {call}.")
                    } else {
                        format!(
                            "{name} holds a slice of the String that {call}’s result refers to."
                        )
                    }
                } else if source.token(*origin).starts_with('[') {
                    format!("{name} holds an immutable reference to {call}.")
                } else {
                    format!("{name} holds the immutable reference returned by {call}.")
                };
                assert_eq!(sentence, expected);
            }
        } else if reference && sentence.contains(" is an immutable reference into ") {
            assert!(self.returns.slices.contains(slot));
            assert_eq!(details.pieces.len(), 2);
        } else if object {
            assert!(reference);
            for site in origins.calls {
                let call = self.returns.calls[&site].0;
                assert!(links.contains(&site), "{sentence}");
                if call.ends_with(']') {
                    assert!(sentence.contains(call), "{sentence}");
                } else if self.returns.slices.contains(slot)
                    && self.returns.via_string.contains(&site)
                {
                    assert!(
                        sentence.contains(&format!(
                            "a slice of the String that {call}’s result refers to"
                        )),
                        "{sentence}"
                    );
                } else if self.returns.mutable.contains_key(&site) && !pointer {
                    assert!(
                        sentence
                            .contains(&format!("reborrow of the reference that {call} returned")),
                        "{sentence}"
                    );
                } else {
                    assert!(
                        sentence.contains(&format!("the {kind} reference that {call} returned"))
                            || sentence.contains(&format!("the one that {call} returned"))
                            || (pointer
                                && sentence.contains(&format!(
                                    "a mutable reborrow of the reference that {call} returned"
                                ))),
                        "{sentence}"
                    );
                }
                if let Some(inputs) = self.returns.chosen(site, &visits) {
                    assert!(
                        inputs
                            .keys()
                            .all(|&site| path.contains(&source.bytes(site))),
                        "{sentence}"
                    );
                }
            }
            for s in origins.owners {
                let (_, owner, where_, external, ..) = headers[s];
                assert!(links.contains(&where_), "{sentence}");
                if !external {
                    assert!(sentence.contains(owner), "{sentence}");
                }
            }
            if origins.heads.len() > 1 {
                assert!(branching);
                for site in origins.heads {
                    assert!(links.contains(&site), "{sentence}");
                }
            }
            if pointer && read && active.is_empty() {
                assert!(write);
            }
        } else if invalid.is_empty() && !extension && active.is_empty() && !moved {
            assert!(premises.is_empty(), "{sentence}: {premises:?}");
        }
        if !read
            && reference
            && other.is_none()
            && !moved
            && active.is_empty()
            && !may_be_empty
            && !extension
            && invalid.is_empty()
        {
            assert_eq!(sentence, format!("{name} has no value yet."));
        }
        let declaration = source.bytes(token);
        let annotation = self
            .types
            .get(slot)
            .filter(|_| !read && source.text[declaration.end..].trim_start().starts_with(';'))
            .map(|ty| (declaration, ty.as_str()));
        // The printed reason above has already been checked against
        // the receipt, or against all predecessors for a new conflict.
        // A single edit can produce further diagnostics. Recover their
        // possible loans independently, including later installations
        // into a name that supplied this one before the installation.
        let mut demanded = Vec::new();
        if !extension && (!invalid.is_empty() || moved_holder) {
            self.possible(source, slot, headers, &mut demanded);
            if trace_inputs {
                self.product_sites(source, slot, None, |site, _| {
                    if !demanded.contains(&site) {
                        demanded.push(site);
                    }
                });
            }
            assert!(
                path.iter().all(|site| demanded.contains(site)),
                "{sentence}"
            );
        }
        demanded.retain(|p| !path.contains(p));
        for (declaration, conflict) in &mut invalid {
            let (&id, _) = headers.iter().find(|(_, h)| h.2 == *declaration).unwrap();
            for &site in &self.issues[id] {
                let input = source.bytes(site);
                if (origins.actual.contains_key(&input.start) || path.contains(&input))
                    && !conflict.inputs.contains(&input)
                {
                    if self.exclusive.contains(&site) {
                        conflict.exclusive_inputs.insert(input.start);
                    }
                    conflict.inputs.push(input);
                }
            }
        }
        Question {
            loans: self,
            headers,
            spelling,
            read,
            exclusive,
            fixed,
            through: pointer.then_some(write),
            active,
            active_mut,
            active_shared,
            spent,
            transfer,
            invalid: invalid.into_values().collect(),
            moved_holder,
            may_be_empty,
            may_have_moved,
            path,
            demanded,
            actual: origins.actual,
            extension,
            self_conflict,
            annotation,
        }
    }
}
