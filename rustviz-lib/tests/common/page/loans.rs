//! Recover the issuing sites from the marks, separately for each
//! visit. The set of possible lifetime predecessors is larger. A
//! proposed use may require a loan through an edge on another arm.
use super::*;

mod edits;
mod extension;
pub(super) use extension::Arms;
pub(super) mod paired;

type Token = [usize; 3];
pub(super) type Headers<'a> = BTreeMap<&'a str, (usize, &'a str, Token, bool, bool, bool)>;

pub(super) type Suppliers<'a> = BTreeMap<(&'a str, u32), BTreeMap<usize, Supply<'a>>>;

#[derive(Clone, Copy)]
pub(super) struct Supply<'a> {
    pub at: usize,
    pub from: &'a str,
    pub issue: Option<Token>,
    pub binding: Option<Binding>,
}

// The written test and one binding can both create loans.
// The tested pointer can instead be shared, and a binding
// can simply copy its address. Keep just the actual issues,
// separately from the path of the received value.
#[derive(Clone, Copy)]
pub(super) struct Binding {
    pub base: Token,
    pub receipt: Token,
    pub read: usize,
    pub issued: bool,
}

impl Supply<'_> {
    fn charges(self) -> [Option<(Token, usize)>; 2] {
        [
            self.issue.map(|t| (t, self.at)),
            self.binding.filter(|b| b.issued).map(|b| (b.base, b.read)),
        ]
    }
    fn input(self) -> usize {
        self.binding.map_or(self.at, |b| b.read)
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
    // The operands of one result can be disjoint parts of a
    // single binding. Each issue still has exactly one base.
    pub mutable: BTreeMap<Token, BTreeMap<Token, &'a str>>,
    pub slices: BTreeSet<&'a str>,
    pub via_string: BTreeSet<Token>,
    pub optional: BTreeSet<Token>,
    pub origins: BTreeMap<&'a str, Token>,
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
    fn borrowed_inputs(&self, via: Token, visit: u32) -> BTreeSet<(&'a str, Token, usize)> {
        let mut pending = self
            .origins
            .iter()
            .filter_map(|(&id, &site)| (site == via).then_some(id))
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        let mut loans = BTreeSet::new();
        while let Some(call) = pending.pop() {
            if !seen.insert(call) {
                continue;
            }
            for &(to, v, from, input) in &self.required {
                if to != call || v != visit {
                    continue;
                }
                match input {
                    Argument::Loan(issue, at) => {
                        loans.insert((from, issue, at));
                    }
                    Argument::Nested => pending.push(from),
                    Argument::Name(_) => {}
                }
            }
        }
        loans
    }

    // Read the required arguments from the result mark, independently
    // of any later explanation of a conflict. A forwarded address
    // has a return arrow with a function at each end.
    pub fn inputs(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        places: &fields::Places<'a>,
    ) {
        let mut given = BTreeMap::<(Token, u32), Vec<_>>::new();
        let mut results = Vec::new();
        for mark in group.children() {
            if mark.attribute("data-rv-kind") != Some("arrow") {
                continue;
            }
            let from = mark.attribute("data-rv-var").unwrap();
            match mark.attribute("data-rv-event") {
                Some("borrow" | "copy" | "slice") => {}
                Some("move") if self.origins.contains_key(from) => {}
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
            let returned = nested || self.origins.contains_key(from);
            if !borrow && !returned && !places.pointers.contains(from) {
                continue;
            }
            let d = caption(mark, source);
            let site = d.pieces[0][0];
            if nested
                || mark
                    .attribute("data-rv-to")
                    .is_some_and(|to| to.starts_with('f'))
            {
                let input = if nested {
                    Argument::Nested
                } else if borrow {
                    Argument::Loan(site, supply_track(mark))
                } else {
                    Argument::Name(supply_track(mark))
                };
                // The selector is a second link on the argument,
                // before the link to the callee. A required borrow
                // there also depends on the pointer used as base.
                let field = places.selected.get(&site);
                if let Some((key, _)) = field {
                    assert_eq!(&d.pieces[1], key);
                }
                let head = d.pieces[1 + usize::from(field.is_some())][0];
                let from = places.base(from);
                for visit in visits(mark) {
                    given
                        .entry((head, visit))
                        .or_default()
                        .push((from, site, input));
                }
            }
            if returned {
                results.push((mark, from, d));
            }
        }
        for (mark, function, d) in results {
            for visit in visits(mark) {
                let Some(arguments) = given.get(&(d.pieces[0][0], visit)) else {
                    continue;
                };
                for part in &d.pieces[2..] {
                    let mut matches = arguments.iter().filter(|(_, [row, a, b], _)| {
                        part.iter()
                            .any(|[n, start, end]| row == n && start <= a && b <= end)
                    });
                    // String literals have no variable or local borrow.
                    if let Some(&(from, site, input)) = matches.next() {
                        assert!(matches.next().is_none(), "two inputs at {site:?}");
                        self.required.insert((function, visit, from, input));
                    }
                }
                if let Some(inputs) = self.mutable.get(&d.pieces[0][0]) {
                    let actual = self.borrowed_inputs(d.pieces[0][0], visit);
                    assert_eq!(actual.len(), inputs.len());
                    for (base, site, _) in actual {
                        assert_eq!(inputs[&site], base);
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
    inputs: BTreeMap<usize, Vec<Bytes>>,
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
        let word = |s: &'a str| {
            // A displayed selection can have one or more
            // parenthesized variants. The space before each
            // belongs to the place. Require the exact suffix
            // recovered independently from the pattern.
            let boundary = |part: &str| part.find([' ', ',']).unwrap_or(part.len());
            let mut end = boundary(s);
            while let Some(more) = s[end..].strip_prefix(" (") {
                let n = boundary(more);
                if !more[..n].contains(')') {
                    break;
                }
                end += 2 + n;
            }
            s.split_at(end)
        };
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
                    // One verb can carry several dates. Finish
                    // that list before looking for a new subject.
                    let digits = |c: char| c.is_ascii_digit();
                    let date = &rest[n + 5..];
                    let mut tail = date.trim_start_matches(digits);
                    if tail.len() == date.len() {
                        return None;
                    }
                    if let Some(rest) = tail.strip_prefix(" or earlier") {
                        tail = rest;
                    } else if let Some(other) = tail.strip_prefix(" or L") {
                        let after = other.trim_start_matches(digits);
                        if after.len() < other.len() {
                            tail = after;
                        }
                    }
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
                    if last.is_none() && !phrase.contains("’s arguments were ready, on L") {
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
    pub missing: Vec<Bytes>,
    spent: Vec<Bytes>,
    transfer: Option<Bytes>,
    invalid: Vec<Conflict>,
    moved_pointer: bool,
    pub may_be_empty: bool,
    awaiting: bool,
    ways: u64,
    // A rejected use can impose additional constraints even if
    // checking initialization already fails.
    path: Vec<Bytes>,
    // Excluded from the evidence for a past loss. Only an
    // additional diagnostic on the edited program may use one.
    demanded: Vec<Bytes>,
    // Mutable loans made *through* this same name and reaching its
    // declaration again. A demand can conflict with one at the edit.
    cycles: Vec<Bytes>,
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
    addresses: BTreeSet<(Token, Vec<Token>)>,
    calls: BTreeSet<Token>,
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
        self.moved_pointer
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
            let mut steps = Vec::new();
            let mut caller = None;
            // A receipt can start a chain of transfers on the
            // same track. A self-assignment must read the receipt
            // strictly above it. No receipt can *finish* a chain
            // with another installation in the same place.
            let mut until = at;
            while let Some((&y, &supply)) = self
                .suppliers
                .get(&(holder, visit))
                .and_then(|all| all.range(..=until).next_back())
            {
                let Supply {
                    at,
                    from,
                    issue: origin,
                    binding,
                } = supply;
                assert!(seen.insert((holder, y)), "cycle within one visit");
                assert!(at <= y);
                until = supply.input() - usize::from(from == holder);
                if from == "caller" {
                    caller = Some(holder);
                }
                if from == "subject" {
                    assert!(binding.is_none() && source.result_input(origin.unwrap()).is_some());
                } else if !headers.contains_key(from) {
                    assert!(origin.is_none());
                    if let Some(&call) = self.returns.origins.get(from) {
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
                if !through_result {
                    if let Some(b) = binding {
                        steps.extend([b.receipt, b.base]);
                    } else {
                        steps.extend(origin);
                    }
                }
                for (issue, when) in supply.charges().into_iter().flatten() {
                    let site = source.issue_span(issue);
                    if through_result {
                        assert_eq!(result.actual[&site.start][&visit], Some(when));
                    } else {
                        head.get_or_insert(issue);
                        result.record(visit, site, None);
                    }
                }
                holder = from;
            }
            if !through_result {
                if let Some(h) = headers.get(caller.unwrap_or(holder)) {
                    steps.reverse();
                    result.addresses.insert((h.2, steps));
                }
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
            let mut follow = |from, issues: [Option<(Token, usize)>; 2], prior| {
                for (site, track) in issues.into_iter().flatten() {
                    record(source.issue_span(site), track);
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
                        let y = s.input() - usize::from(to == s.from);
                        follow(s.from, s.charges(), Some((visit, y)));
                    }
                } else {
                    for s in supplies.values() {
                        follow(s.from, s.charges(), None);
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
                follow(from, [input.issue(), None], prior);
            }
        }
    }

    pub fn ask<'b>(
        &'b self,
        source: &Source<'_>,
        mark: Node<'_, '_>,
        headers: &'b Headers<'b>,
        places: &'b fields::Places<'a>,
        slot: &'a str,
        spelling: &'b str,
        other: Option<Token>,
        details: &Details,
        transfer: Option<Bytes>,
        visits: impl Iterator<Item = u32>,
    ) -> Question<'b> {
        let &(_, name, token, reference, pointer, fixed) = &headers[slot];
        let root = places.base(slot);
        let field = places.fields.get(slot);
        let indirect = field.is_some() && places.pointers.contains(root);
        let prefix = if field.is_some() { 3 } else { 1 };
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
        let target = if pointer {
            format!("what {name} points to")
        } else {
            name.to_owned()
        };
        let whole = if pointer {
            format!("*{name}")
        } else {
            name.to_owned()
        };
        let incomplete = sentence.contains(&format!("You can’t use {whole} as a whole."));
        let missing = if incomplete {
            places.partial(source, name, &details.pieces, sentence, &self.exclusive)
        } else {
            vec![]
        };
        let possible_result = sentence.contains(&format!(" may keep {target} borrowed mutably"));
        let effect = if possible_result { "may keep" } else { "keeps" };
        let via_pointer =
            sentence.contains(&format!(" {effect} what {name} points to borrowed mutably"));
        let requires_result =
            via_pointer || sentence.contains(&format!(" {effect} {name} borrowed mutably"));
        if requires_result {
            let via = details.pieces[prefix + 1 + usize::from(other.is_some())][0];
            let (call, owner) = &self.returns.calls[&via];
            if let Some(inputs) = self.returns.mutable.get(&via) {
                let mut matching = inputs.keys().filter(|s| {
                    inputs[*s] == root
                        && places
                            .selected
                            .get(*s)
                            .map_or(slot == root, |(_, p)| p == name)
                });
                let issue = matching.next().expect("missing required input");
                assert!(matching.next().is_none());
                assert_eq!(headers[slot].1, name);
                assert!(self.exclusive.contains(issue) && self.issues[slot].contains(issue));
                // A mutable result moves the address into the receiver.
                // Follow the particular receipt still there at this gap.
                let holder = details.pieces[prefix + usize::from(other.is_some())][0];
                let (&binding, _) = headers
                    .iter()
                    .find(|(_, h)| h.2 == holder && h.3)
                    .expect("missing receiver of the mutable result");
                let at = track(mark.first_element_child().unwrap()).next().unwrap();
                let visits_with_input = visits
                    .iter()
                    .filter(|&&v| {
                        let current = self.actual(source, binding, std::iter::once(v), headers, at);
                        current.calls.contains(&via)
                            && current.path.contains(&source.issue_span(*issue))
                    })
                    .count();
                assert_ne!(visits_with_input, 0, "{sentence}");
                assert!(
                    !possible_result || visits_with_input < visits.len(),
                    "{sentence}"
                );
            } else if via_pointer || owner.as_deref() != Some(name) {
                // The result can be a view through a mutable reference.
                // Follow the required input and its own borrowing arrows
                // on this visit all the way to the protected owner.
                let through = owner
                    .as_deref()
                    .and_then(|s| s.strip_prefix("what "))
                    .and_then(|s| s.strip_suffix(" points to"))
                    .expect("missing immediate owner");
                let protected = self.issues[slot]
                    .iter()
                    .filter(|&loan| self.exclusive.contains(loan))
                    .map(|loan| source.bytes(*loan))
                    .collect::<Vec<_>>();
                let reaches = |v| {
                    for (input, issue, at) in self.returns.borrowed_inputs(via, v) {
                        if self.exclusive.contains(&issue)
                            || !self
                                .issues
                                .get(input)
                                .is_some_and(|sites| sites.contains(&issue))
                            || !headers.get(input).is_some_and(|h| h.1 == through && h.4)
                        {
                            continue;
                        }
                        let origin = self.actual(source, input, std::iter::once(v), headers, at);
                        if origin.path.iter().any(|site| protected.contains(site)) {
                            return true;
                        }
                    }
                    false
                };
                assert!(
                    visits.iter().copied().any(reaches),
                    "missing chain to {name} in {sentence}"
                );
                assert_eq!(via_pointer, pointer);
            }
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
        let active_mut = requires_result
            || present(" borrowed mutably by ")
            || present(" borrowed mutably through ")
            || present(" borrowed mutably for ");
        let active_shared = present(" borrowed immutably by ")
            || present(" borrowed immutably through ")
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
                    active.push((source.issue_span(p), self.exclusive.contains(&p)));
                }
            }
            assert!(!active.is_empty(), "{sentence}");
        }
        let at = track(mark.first_element_child().unwrap()).next().unwrap();
        let origins = self.actual(source, root, visits.iter().copied(), headers, at);
        let mut path = origins.path;
        let may_be_empty = sentence.starts_with(&format!("{name} may have no value yet"));
        if may_be_empty {
            assert!(visits.len() >= 2 && !read && !exclusive);
        }
        let moved = sentence.split(". ").any(|s| {
            s.starts_with(&format!("{name} moved on L"))
                || s.starts_with(&format!("{name} may have moved on L"))
                || s.starts_with(&format!(
                    "{name} may have no value yet or may have moved on L"
                ))
        });
        let moved_pointer = pointer && moved;
        let mut spent = vec![];
        // Use item indices so a second first conflict can name
        // the *same* issue again. The ranges themselves are unique.
        let links: Vec<_> = item
            .pieces
            .iter()
            .map(|&n| {
                let pieces = &details.pieces[n - 1];
                if pieces.len() > 1
                    && !places.selected.values().any(|(k, _)| k == pieces)
                    && !self.returns.calls.contains_key(&pieces[0])
                {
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
                            let origin =
                                self.actual(source, input, std::iter::once(v), headers, at);
                            active
                                .iter()
                                .any(|(issue, mutable)| *mutable && origin.path.contains(issue))
                        };
                        assert!(
                            visits.iter().any(reaches),
                            "no loan through receiver in {sentence}"
                        );
                    }
                }
                pieces[0]
            })
            .collect();
        assert_eq!(links[0], token);
        let premises =
            &links[prefix + usize::from(other.is_some_and(|s| !links[..prefix].contains(&s)))..];
        let extension = [
            "would make ",
            "would conflict with ",
            "here would also keep ",
            "here could also keep ",
        ]
        .iter()
        .any(|suffix| sentence.contains(&format!("Using {name} {suffix}")));
        let mut self_conflict = None;
        let mut invalid = BTreeMap::<Token, Conflict>::new();
        let issuer = |owner: Token, site: Token| {
            headers.iter().find_map(|(s, (_, label, declaration, ..))| {
                (*declaration == owner
                    && !places.fields.contains_key(s)
                    && self.issues.get(s).is_some_and(|u| u.contains(&site)))
                .then_some((*s, *label))
            })
        };
        if extension {
            assert!((reference || indirect) && !read);
            if !branching {
                assert!(self.suppliers.values().any(|s| s.len() > 1));
            }
            let [owner, site, rest @ ..] = premises else {
                panic!("missing extension links")
            };
            let site = &source.occurrence(*site, rest.first().copied());
            let (_, place) = issuer(*owner, *site).expect("extension without a loan");
            let mutable = self.exclusive.contains(site);
            self.possible(source, root, headers, &mut path);
            let issued = source.issue_span(*site);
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
        } else if (reference || indirect) && !read && !incomplete {
            // A common call, then the other required issues, precede
            // the declaration, issue and first loss, each with any selectors.
            let mut proof = premises;
            let mut call_site = None;
            let mut other_inputs = BTreeSet::new();
            // Replacing the pointer itself may reopen it. Writing
            // through that invalid pointer cannot do so.
            let old = !indirect && !fixed && other.is_none();
            if let Some((&site, (call, kept))) = proof
                .first()
                .and_then(|site| self.returns.calls.get_key_value(site))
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
                        path.contains(&source.issue_span(*issue)),
                        "unrelated required input: {sentence}"
                    );
                    let selected = places.leg(source, proof);
                    proof = &proof[1 + usize::from(selected.is_some())..];
                }
            } else {
                assert!(!sentence.contains(" would keep "), "{sentence}");
            }
            let mut obstructed = BTreeSet::new();
            let mut tail = proof;
            while let [owner, site, _, ..] = tail {
                let site = &source.occurrence(*site, tail.get(2).copied());
                let Some((id, label)) = issuer(*owner, *site) else {
                    break;
                };
                let mutable = self.exclusive.contains(site);
                let mut claims = Conflict::default();
                let issued = places.leg(source, &tail[1..]);
                let first = 2 + usize::from(issued.is_some() || *site != tail[1]);
                let act = &tail[first..];
                let lost = places.leg(source, act);
                let mut count = 1;
                let mut obstacle = source.bytes(act[0]);
                let obstruction = &source.occurrence(act[0], act.get(1).copied());
                if let Some((range, target)) = lost {
                    count += 1;
                    assert_eq!(fields::split(&target).0, label);
                    obstacle = range;
                    claims.past(sentence, &target, mutable);
                    if act.len() > 2
                        && claims.actions.contains(&Action::Mutable)
                        && self.exclusive.contains(obstruction)
                    {
                        let method = act[2];
                        if source.bytes(method).start >= obstacle.end
                            && source.text[obstacle.end..source.bytes(method).start].trim() == "."
                        {
                            assert!(
                                sentence.contains(&format!(
                                    "{target} was borrowed mutably on L{}",
                                    method[0]
                                )) || sentence.contains(&format!(
                                    " once {}’s arguments were ready, on L",
                                    source.token(method)
                                )) || branching
                                    && sentence.contains(&format!(
                                        "{target} may have been borrowed mutably"
                                    ))
                            );
                            obstacle = source.bytes(method);
                            count += 1;
                        }
                    }
                } else {
                    if *obstruction != act[0] {
                        count += 1;
                        obstacle = source.issue_span(*obstruction);
                    }
                    claims.past(sentence, label, mutable);
                }
                if claims.actions.is_empty() {
                    break;
                }
                tail = &act[count..];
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
                let issued = source.issue_span(*site);
                assert!(path.contains(&issued), "unrelated issue: {sentence}");
                let c = invalid.entry(*owner).or_default();
                c.actions.extend(claims.actions);
                // Only the loans overlapping this access compete
                // for its first diagnostic, even at a single call.
                let inputs = c.inputs.entry(obstacle.start).or_default();
                for &candidate in &self.issues[id] {
                    if !places.meet(candidate, *obstruction) {
                        continue;
                    }
                    let input = source.issue_span(candidate);
                    if origins.actual.contains_key(&input.start) && !inputs.contains(&input) {
                        if self.exclusive.contains(&candidate) {
                            c.exclusive_inputs.insert(input.start);
                        }
                        inputs.push(input);
                    }
                }
                assert!(inputs.contains(&issued), "{sentence}");
                let pair = Pair {
                    issue: issued,
                    exclusive: mutable,
                    site: obstacle,
                };
                assert!(!c.pairs.contains(&pair));
                if !branching {
                    c.line = super::dates::number_in(sentence);
                }
                c.pairs.push(pair);
            }
            if let Some(call) = call_site {
                assert!(!obstructed.is_empty(), "{sentence}");
                if let Some(inputs) = self.returns.mutable.get(&call) {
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
                let rest = denial
                    .strip_prefix(&format!("{name}{suffix}"))
                    .expect("wrong subject of loss");
                assert!(rest.starts_with([',', '.']));
                if !branching {
                    assert!(tail.is_empty(), "{sentence} {tail:?}");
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
            if branching && field.is_none() {
                let mut latest = 0;
                let mut claims = vec![];
                let mut links = premises.iter().rev().peekable();
                while let Some(&site) = links.next() {
                    if let Some(from) = source.incoming(site) {
                        if !places.selected.contains_key(&site)
                            && premises.iter().any(|&s| {
                                source.bytes(s) == from
                                    && source.token(s).trim_start_matches("r#")
                                        == spelling.trim_start_matches("r#")
                            })
                        {
                            claims.push(site);
                            links.next_if(|&&s| source.bytes(s) == from);
                            continue;
                        }
                    }
                    // A field's receiving name can shadow the
                    // subject, including on a different line. The
                    // selector belongs to that address, even if the
                    // two identifiers have the same spelling.
                    if places.selected.contains_key(&site)
                        || self.issues.get(slot).is_some_and(|all| all.contains(&site))
                        || source.token(site).trim_start_matches("r#")
                            != spelling.trim_start_matches("r#")
                    {
                        break;
                    }
                    // A shadowing receiver may already be cited by
                    // the lookup clause. Count that same link here.
                    claims.push(source.occurrence(site, other));
                }
                assert!(!claims.is_empty(), "{sentence}");
                if sentence.contains(". Otherwise, ") {
                    assert_eq!(claims.len(), 1);
                    assert_eq!(active.len(), 1);
                    assert_eq!(details.pieces.len(), 5);
                    self.arms.opposite(source, mark, name, claims[0], sentence);
                }
                for site in claims.into_iter().rev() {
                    let date = source.supplied_on(site, site);
                    assert!(date >= latest && date <= number(mark, "data-rv-line"));
                    latest = date;
                    if may_be_empty || (!reference && !active.is_empty()) {
                        spent.push(source.issue_span(site));
                    }
                }
                assert!(sentence.contains(&format!("L{latest}")));
            } else if moved_pointer {
                assert_eq!(details.pieces.len(), 1);
                assert!(sentence.contains(&format!(", so you can’t use {name}")));
            }
        }
        if !active.is_empty() && other.is_none() {
            assert_eq!(
                read,
                !active_mut
                    && !incomplete
                    && !moved
                    && !may_be_empty
                    && invalid.is_empty()
                    && !extension,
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
        if reborrow || received {
            assert!(reference && other.is_none() && !premises.is_empty());
            assert_eq!(
                origins.calls,
                premises.iter().copied().collect(),
                "{sentence}"
            );
            for origin in premises {
                let call = self.returns.calls[origin].0;
                let expected = if reborrow {
                    let inputs = &self.returns.mutable[origin];
                    assert!(path.len() > inputs.len());
                    assert!(inputs
                        .keys()
                        .all(|&site| path.contains(&source.issue_span(site))));
                    if !branching {
                        let base = &path[path.len() - inputs.len()..];
                        assert!(inputs
                            .keys()
                            .all(|&site| base.contains(&source.issue_span(site))));
                    }
                    if pointer {
                        format!("{name} holds a mutable reborrow of the reference returned by {call}. You can read or write through {name}.")
                    } else {
                        format!("{name} holds an immutable reborrow of the reference returned by {call}.")
                    }
                } else if let Some(inputs) = self.returns.mutable.get(origin) {
                    assert!(
                        pointer
                            && inputs
                                .keys()
                                .all(|&site| path.contains(&source.issue_span(site)))
                    );
                    if !branching {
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
            if origins.calls.is_empty()
                && origins
                    .addresses
                    .iter()
                    .any(|(_, steps)| steps.iter().any(|s| places.selected.contains_key(s)))
            {
                places.referent(source, details, sentence, &origins.addresses);
            }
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
                if let Some(inputs) = self.returns.mutable.get(&site) {
                    assert!(
                        inputs
                            .keys()
                            .all(|&site| path.contains(&source.issue_span(site))),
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
        } else if invalid.is_empty() && !extension && active.is_empty() && !incomplete {
            if let Some(part) = field {
                places.check_part(source, part, token, premises, sentence);
            } else if !moved {
                assert!(premises.is_empty(), "{sentence}: {premises:?}");
            }
        }
        let awaiting = !read
            && reference
            && other.is_none()
            && !moved
            && active.is_empty()
            && !may_be_empty
            && !extension
            && invalid.is_empty();
        if awaiting {
            assert_eq!(sentence, format!("{name} has no value yet."));
        }
        let declaration = source.bytes(token);
        let annotation = self
            .types
            .get(root)
            .filter(|_| !read && source.text[declaration.end..].trim_start().starts_with(';'))
            .map(|ty| (declaration, ty.as_str()));
        // The printed reason above has already been checked against
        // the receipt, or against all predecessors for a new conflict.
        // A single edit can produce further diagnostics. Recover their
        // possible loans independently, including later installations
        // into a name that supplied this one before the installation.
        let mut demanded = Vec::new();
        if !extension
            && (!invalid.is_empty() || moved_pointer || awaiting || may_be_empty && reference)
        {
            self.possible(source, root, headers, &mut demanded);
            assert!(
                path.iter().all(|site| demanded.contains(site)),
                "{sentence}"
            );
        }
        demanded.retain(|p| !path.contains(p));
        let mut cycles = Vec::new();
        if pointer && !invalid.is_empty() && !extension {
            for &issue in self.issues.get(root).into_iter().flatten() {
                if self.exclusive.contains(&issue) {
                    let site = source.issue_span(issue);
                    if (path.contains(&site) || demanded.contains(&site))
                        && self.arms.intersect(site.start, extension::arrivals(mark)) != 0
                        && !cycles.contains(&site)
                    {
                        cycles.push(site);
                    }
                }
            }
            cycles.sort_unstable_by_key(|s| s.start);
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
            moved_pointer,
            missing,
            may_be_empty,
            awaiting,
            ways: extension::arrivals(mark),
            path,
            demanded,
            cycles,
            actual: origins.actual,
            extension,
            self_conflict,
            annotation,
        }
    }
}

#[test]
fn a_variant_field_names_neither_its_parent_nor_a_sibling() {
    let clause = "a (Some).text and b (Pair/0) were borrowed mutably on L6";
    for name in ["a (Some).text", "b (Pair/0)"] {
        let (found, verb) = predicate(clause, name);
        assert!(found);
        assert_eq!(verb, " was borrowed mutably on L6");
    }
    for name in ["a", "a (Some)", "b", "b (Pair/1)"] {
        assert!(!predicate(clause, name).0);
    }
}

#[test]
fn the_last_date_precedes_the_next_subject() {
    for (words, subject, action) in [
        (
            "a was borrowed mutably on L27 or earlier, and b may have been read on L19",
            "a",
            Action::Mutable,
        ),
        (
            "a was borrowed mutably on L27 or earlier, and b may have been read on L19",
            "b",
            Action::Read,
        ),
        (
            "a may have been borrowed mutably on L16 or L20, or b may have been reassigned on L24",
            "a",
            Action::Mutable,
        ),
        (
            "a may have been borrowed mutably on L16 or L20, or b may have been reassigned on L24",
            "b",
            Action::Assign,
        ),
    ] {
        let mut c = Conflict::default();
        c.past(words, subject, true);
        assert_eq!(c.actions, [action].into());
    }
}
