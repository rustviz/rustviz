//! Recover the issuing sites from the marks, separately for each
//! visit. The set of possible lifetime predecessors is larger. A
//! proposed use may require a loan through an edge on another arm.
use super::*;

mod edits;
mod elements;

type Token = [usize; 3];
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

#[derive(Default)]
pub(super) struct Results<'a> {
    pub mutable: BTreeMap<Token, Token>,
    pub slices: BTreeSet<&'a str>,
    pub via_string: BTreeSet<Token>,
    pub origins: BTreeMap<&'a str, Token>,
    pub(super) elements: BTreeMap<&'a str, (Token, &'a str)>,
    pub calls: BTreeMap<Token, (&'a str, Option<String>)>,
    // A shared result can keep more than one argument alive.
    pub(super) required: BTreeSet<(&'a str, u32, &'a str, Option<Token>)>,
}

impl<'a> Results<'a> {
    pub fn link(&mut self, function: &'a str, site: Token, name: &'a str, owners: Option<String>) {
        assert!(self.origins.insert(function, site).is_none());
        assert!(self.calls.insert(site, (name, owners)).is_none());
    }

    // Read the required arguments from the result mark, independently
    // of any later explanation of a conflict. For a nested call the
    // result is delivered at a function symbol instead of an arrow.
    pub fn inputs(&mut self, group: Node<'a, '_>, source: &Source<'_>, pointers: &BTreeSet<&str>) {
        self.element_copies(group, source, pointers);
        let mut given = BTreeMap::<(Token, u32), Vec<_>>::new();
        let mut results = Vec::new();
        for mark in group.children() {
            let nested = match mark.attribute("data-rv-kind") {
                Some("fn")
                    if mark
                        .attribute("data-tooltip-text")
                        .is_some_and(|text| text.contains(" is passed to ")) =>
                {
                    true
                }
                Some("arrow")
                    if matches!(
                        mark.attribute("data-rv-event"),
                        Some("borrow" | "copy" | "slice")
                    ) =>
                {
                    false
                }
                _ => continue,
            };
            let from = mark.attribute("data-rv-var").unwrap();
            let borrow = mark.attribute("data-rv-event") == Some("borrow");
            let returned = nested || self.origins.contains_key(from);
            if !borrow && !returned && !pointers.contains(from) {
                continue;
            }
            let d = caption(mark, source);
            let site = d.pieces[0][0];
            if nested
                || mark
                    .attribute("data-rv-to")
                    .is_some_and(|to| to.starts_with('f'))
            {
                let head = d.pieces[1][0];
                for visit in visits(mark) {
                    given
                        .entry((head, visit))
                        .or_default()
                        .push((from, site, borrow));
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
                    if let Some(&(from, site, borrow)) = matches.next() {
                        assert!(matches.next().is_none(), "two inputs at {site:?}");
                        self.required
                            .insert((function, visit, from, borrow.then_some(site)));
                    }
                }
            }
        }
    }
}

pub(super) fn using(source: &Source<'_>, call: &str, site: Token) -> String {
    // Index has a real result but no method name in the program.
    if source.token(site).starts_with('[') {
        assert_eq!(call, "Index::index");
        " Using".to_owned()
    } else {
        format!(" By {call}’s signature, using")
    }
}

pub(super) struct Loans<'a> {
    pub returns: Results<'a>,
    pub issues: BTreeMap<&'a str, Vec<Token>>,
    pub exclusive: BTreeSet<Token>,
    pub suppliers: Suppliers<'a>,
    pub inputs: BTreeMap<(&'a str, u32), Vec<Supply<'a>>>,
    pub containers: BTreeSet<&'a str>,
    pub types: BTreeMap<&'a str, String>,
}

// A reason can be stated once for several loans, or in several
// clauses with different degrees of certainty for a single loan.
// Keep *pairs*, since two issues can have the same first obstacle.
#[derive(Default)]
struct Conflict {
    codes: BTreeSet<&'static str>,
    pairs: Vec<(Bytes, Bytes)>,
    shared: Vec<Bytes>,
}

impl Conflict {
    fn past(&mut self, sentence: &str, owner: &str, mutable: bool) {
        let verbs = [
            (" moved on L", " moved on L", "E0505"),
            (" was reassigned on L", " been reassigned on L", "E0506"),
            (
                " was borrowed mutably on L",
                " been borrowed mutably on L",
                if mutable { "E0499" } else { "E0502" },
            ),
            (
                " went out of scope on L",
                " gone out of scope on L",
                "E0597",
            ),
            (
                " was updated on L",
                " been updated on L",
                if mutable { "E0503" } else { "E0506" },
            ),
            (" was read on L", " been read on L", "E0503"),
            (
                " was borrowed immutably on L",
                " been borrowed immutably on L",
                "E0502",
            ),
        ];
        for text in sentence.split(". ") {
            if text.contains(&format!(
                " borrowed {owner} mutably once its arguments were ready, on L"
            )) {
                assert!(!mutable);
                self.codes.insert("E0502");
            }
            // Conjuncts divide at dates, never at the comma between
            // an activation and its date. Disjunctions within a single
            // reason are read together.
            let mut rest = text.split_once(", so ").map_or(text, |(p, _)| p);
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
                let subject = phrase.starts_with(&format!("{owner} "))
                    || phrase.starts_with(&format!("What {owner} points to "))
                    || phrase.starts_with(&format!("what {owner} points to "));
                let possible = phrase.contains(" may have ");
                let mut last = None;
                for (certain, alternative, code) in verbs {
                    if phrase.contains(if possible { alternative } else { certain }) {
                        if subject {
                            if code == "E0503" {
                                assert!(mutable)
                            }
                            self.codes.insert(code);
                        }
                        if !possible {
                            last = Some(code)
                        }
                    }
                }
                let check = phrase.contains(" checked for a mutable borrow when ");
                if subject && check {
                    assert!(!mutable);
                    assert!(phrase.contains(" started on L"));
                    self.codes.insert("E0502");
                }
                if subject && phrase.contains("’s arguments were ready, on L") {
                    assert!(!mutable);
                    assert!(phrase.contains(if possible {
                        " been borrowed mutably once "
                    } else {
                        " was borrowed mutably once "
                    }));
                    self.codes.insert("E0502");
                }
                if let Some(inherited) = prior {
                    if last.is_none() && !check && !phrase.contains("’s arguments were ready, on L")
                    {
                        if subject {
                            assert!(
                                phrase.starts_with(&format!("{owner} on L"))
                                    || phrase.starts_with(&format!("what {owner} points to on L"))
                            );
                            if inherited == "E0503" {
                                assert!(mutable)
                            }
                            self.codes.insert(inherited);
                        }
                        last = Some(inherited);
                    }
                }
                prior = last;
                rest = next;
            }
        }
    }

    fn future(&mut self, phrase: &str, mutable: bool) {
        let (_, rest) = phrase.split_once(" conflict with the ").unwrap();
        let (event, _) = rest.split_once(" on L").unwrap();
        let code = match event {
            "move" => "E0505",
            "assignment" => "E0506",
            "end of the scope" => "E0597",
            "read" => "E0503",
            "immutable borrow" => "E0502",
            "reservation" | "mutable borrow" if mutable => "E0499",
            "mutable borrow" | "call" => "E0502",
            "update" if mutable => "E0503",
            "update" => "E0506",
            _ => panic!("unrecognized conflict: {phrase}"),
        };
        self.codes.insert(code);
    }
}

pub(super) struct Question<'a> {
    spelling: &'a str,
    pub read: bool,
    pub exclusive: bool,
    fixed: bool,
    through: Option<bool>,
    pub active: Vec<Bytes>,
    pub active_mut: bool,
    pub active_shared: bool,
    // A move on another leg can accompany either a loan or
    // a missing installation. Check both causes separately.
    spent: Vec<Bytes>,
    invalid: Vec<Conflict>,
    moved_holder: bool,
    pub may_be_empty: bool,
    // A rejected use can impose additional constraints even if
    // checking initialization already fails.
    path: Vec<Bytes>,
    extension: bool,
    self_conflict: Option<Bytes>,
    annotation: Option<(Bytes, &'a str)>,
}

#[derive(Default)]
struct Origins<'a> {
    path: Vec<Bytes>,
    heads: BTreeSet<Token>,
    owners: BTreeSet<&'a str>,
    calls: BTreeSet<Token>,
    elements: BTreeSet<(Token, &'a str)>,
}

impl Question<'_> {
    pub fn lost_borrow(&self) -> bool {
        !self.invalid.is_empty() || self.self_conflict.is_some()
    }

    pub fn moved(&self) -> bool {
        self.moved_holder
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
                        self.predecessors(source, from, Some(visit), &mut result.path);
                    }
                }
                if let Some(at) = origin {
                    head.get_or_insert(at);
                    let site = source.bytes(at);
                    if !result.path.contains(&site) {
                        result.path.push(site);
                    }
                }
                holder = from;
            }
            if let Some(at) = head {
                result.heads.insert(at);
                if headers.contains_key(holder) {
                    result.owners.insert(holder);
                }
            }
        }
        result
    }

    fn predecessors(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        visit: Option<u32>,
        path: &mut Vec<Bytes>,
    ) {
        let mut seen = BTreeSet::new();
        let mut stack = vec![slot];
        while let Some(destination) = stack.pop() {
            if seen.insert(destination) {
                let direct = self.suppliers.iter().flat_map(|(&(to, v), all)| {
                    all.values().map(move |s| (to, v, s.from, s.issue))
                });
                for (to, v, from, issue) in direct.chain(self.returns.required.iter().copied()) {
                    if to == destination && visit.is_none_or(|i| v == i) {
                        stack.push(from);
                        if let Some(at) = issue {
                            let bytes = source.bytes(at);
                            if !path.contains(&bytes) {
                                path.push(bytes);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn ask<'b>(
        &'b self,
        source: &Source<'_>,
        mark: Node<'_, '_>,
        headers: &Headers<'_>,
        slot: &'a str,
        spelling: &'b str,
        other: Option<Token>,
        details: &Details,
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
        let requires_result = sentence.contains("’s signature, using ") && kept("mutably");

        if requires_result {
            let via = details.pieces[2 + usize::from(other.is_some())][0];
            let (call, owner) = &self.returns.calls[&via];
            assert_eq!(owner.as_deref(), Some(name));
            assert!(sentence.contains(&format!("By {call}’s signature, using ")));
        }
        let active_mut = kept("mutably")
            || sentence.contains(" borrowed mutably by ")
            || sentence.contains(" borrowed mutably through ")
            || sentence.contains("Rust still needs the mutable borrow of ")
            || sentence.contains("Rust may still need the mutable borrow of ");
        let active_shared = kept("immutably")
            || sentence.contains(" borrowed immutably by ")
            || sentence.contains("Rust still needs the immutable borrow of ")
            || sentence.contains("Rust may still need the immutable borrow of ");
        let reserved = sentence.contains(" has reserved a mutable borrow of ");
        let mut active = Vec::new();
        if active_shared || reserved || active_mut {
            assert!(details.pieces.len() >= 2);
            let conditional = sentence.contains(" may be borrowed ")
                || sentence.contains("Rust may still need ")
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
                    active.push(source.bytes(p));
                }
            }
            assert!(!active.is_empty(), "{sentence}");
        }
        let at = track(mark.first_element_child().unwrap()).next().unwrap();
        let origins = self.actual(source, slot, visits.iter().copied(), headers, at);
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
        let container = self.containers.contains(slot);
        let moved_holder = (pointer || container) && moved;
        if container
            || !origins.elements.is_empty()
            || (reference && sentence.contains(" borrowed across the "))
        {
            // All displayed operands leading to a name on an arrival,
            // up to the selected break. A later conflicting use may
            // reach further back than the currently installed value.
            for &visit in &visits {
                let mut seen = BTreeSet::new();
                let mut pending = vec![slot];
                while let Some(dst) = pending.pop() {
                    if !seen.insert(dst) {
                        continue;
                    }
                    for edge in self.inputs.get(&(dst, visit)).into_iter().flatten() {
                        if edge.at > at {
                            continue;
                        }
                        // A copy drops the outer list address. A store
                        // through a mutable receiver cannot store that
                        // receiver loan back in the list.
                        if let Some(site) = edge
                            .issue
                            .filter(|_| !self.returns.elements.contains_key(dst))
                        {
                            let bytes = source.bytes(site);
                            if !path.contains(&bytes) {
                                path.push(bytes);
                            }
                        }
                        pending.push(edge.from);
                    }
                }
            }
        }
        let mut spent = vec![];
        // Use item indices so a second first conflict can name
        // the *same* issue again. The ranges themselves are unique.
        let links: Vec<_> = item
            .pieces
            .iter()
            .filter_map(|&n| {
                let piece = &details.pieces[n - 1];
                if piece.len() == 1 || self.returns.calls.contains_key(&piece[0]) {
                    return Some(piece[0]);
                }
                // A pending selection can span the whole block computing
                // its key. Match all linked rows to one actual subscript
                // sign in this function before using its opening token.
                if source.token(piece[0]).starts_with('[')
                    && source.token(*piece.last().unwrap()).ends_with(']')
                    && mark.parent_element().unwrap().children().any(|m| {
                        m.attribute("data-rv-kind") == Some("fn")
                            && caption(m, source).pieces.first() == Some(piece)
                    })
                {
                    return Some(piece[0]);
                }
                // At an entrance the link can span the right side.
                // It has to identify a whole leg. Do not use a
                // fragment of it as a name or a conflict witness.
                assert!(!active.is_empty() && branching);
                assert!(
                    mark.parent_element().unwrap().children().any(|m| {
                        m.attribute("data-rv-kind") == Some("leg")
                            && caption(m, source).pieces.as_slice() == std::slice::from_ref(piece)
                    }),
                    "long link in {sentence}"
                );
                None
            })
            .collect();
        assert_eq!(links[0], token);
        let premises = &links[1 + usize::from(other.is_some())..];
        let extension = sentence.starts_with(&format!("Using {name} here would keep "))
            || sentence.contains(&format!("Using {name} would make the "))
            || sentence.contains(&format!("Using {name} would keep the mutable borrow of "))
            || sentence.contains(&format!("Using {name} would keep the immutable borrow of "));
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
            let code = match event {
                "move" => "E0505",
                "assignment" => "E0506",
                "end of its scope" => "E0597",
                "read" if mutable => "E0503",
                "immutable borrow" if mutable => "E0502",
                "mutable borrow"
                | "reservation of a mutable borrow"
                | "start of the mutable borrow"
                | "check for a mutable borrow" => {
                    if mutable {
                        "E0499"
                    } else {
                        "E0502"
                    }
                }
                "update" => {
                    if mutable {
                        "E0503"
                    } else {
                        "E0506"
                    }
                }
                _ => panic!("unexpected conflict in {sentence}"),
            };
            let issued = source.bytes(*site);
            let c = invalid.entry(*owner).or_default();
            c.codes.insert(code);
            if !path.contains(&issued) {
                path.push(issued.clone());
            }
            c.pairs.push((issued, source.bytes(*obstruction)));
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
            let kind = if mutable { "mutable" } else { "immutable" };
            assert!(sentence.contains(&format!("the {kind} borrow of ")));
            assert!(
                sentence.contains(&format!("{place} on L{}", site[0]))
                    || sentence.contains(&format!("what {place} points to on L{}", site[0]))
                    || sentence.contains(&format!("what {place} points to from L{}", site[0]))
            );
            self.predecessors(source, slot, None, &mut path);
            let issued = source.bytes(*site);
            assert!(path.contains(&issued), "unrelated issue: {sentence}");
            if sentence.contains(" alive during that very use") {
                assert!(mutable && *owner == token);
                self_conflict = Some(issued);
            } else {
                let c = invalid.entry(*owner).or_default();
                c.future(sentence, mutable);
                c.pairs.push((issued, source.bytes(rest[0])));
            }
        } else if (reference || container) && !read {
            // A common call, then the other required issues, precede
            // complete triples of declaration, issue and first loss.
            let mut proof = premises;
            let mut call_site = None;
            let mut required = BTreeSet::new();
            let old = !fixed && other.is_none();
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
                assert!(
                    sentence.contains(&format!(".{prefix} {what} would keep {owners} borrowed.")),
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
                    assert!(required.insert(*issue));
                    assert!(
                        path.contains(&source.bytes(*issue)),
                        "unrelated required input: {sentence}"
                    );
                    proof = &proof[1..];
                }
            } else {
                assert!(!sentence.contains(" would keep "), "{sentence}");
            }
            let mut charged = false;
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
                if claims.codes.is_empty() {
                    break;
                }
                if let Some(call) = call_site {
                    if let Some(&input) = self.returns.mutable.get(&call) {
                        assert!(required.is_empty());
                        charged |= input == *site;
                    } else {
                        charged = true;
                    }
                }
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
                        assert!(claims.codes.contains("E0502"));
                    }
                    if claims.codes.contains("E0506") && sentence.contains(" was reassigned on L") {
                        assert!(
                            sentence.contains(&format!(" was reassigned on L{},", obstruction[0]))
                        );
                    }
                }
                let issued = source.bytes(*site);
                assert!(path.contains(&issued), "unrelated issue: {sentence}");
                let c = invalid.entry(*owner).or_default();
                c.codes.extend(claims.codes);
                let pair = (issued, source.bytes(*obstruction));
                assert!(!c.pairs.contains(&pair));
                c.pairs.push(pair);
            }
            assert_eq!(charged, call_site.is_some(), "{sentence}");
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
            if !branching {
                for c in invalid.values() {
                    assert_eq!((c.pairs.len(), c.codes.len()), (1, 1));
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
                    assert!(sentence.contains(&format!("L{},", claims[0][0])));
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
        let object = sentence.starts_with(&format!("{name} is a mutable reference to "))
            || sentence.starts_with(&format!("{name} is an immutable reference to "));
        let write = sentence.ends_with(&format!("You can read or write through {name}."));
        let reborrow = sentence.contains(" reborrow of the reference returned by ");
        let received = sentence.contains(" holds the immutable reference returned by ")
            || sentence.contains(" holds the mutable reference returned by ")
            || sentence.contains(" holds a slice of the String that ");
        if let Some(list) = sentence
            .strip_prefix(&format!(
                "{name} holds an immutable reference copied out of "
            ))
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
                    let issue = self.returns.mutable[origin];
                    assert!(path.len() >= 2 && path.contains(&source.bytes(issue)));
                    if !branching {
                        assert_eq!(path.last(), Some(&source.bytes(issue)));
                    }
                    if pointer {
                        format!("{name} holds a mutable reborrow of the reference returned by {call}. You can read or write through {name}.")
                    } else {
                        format!("{name} holds an immutable reborrow of the reference returned by {call}.")
                    }
                } else if let Some(&issue) = self.returns.mutable.get(origin) {
                    assert!(pointer && path.contains(&source.bytes(issue)));
                    if !branching {
                        assert_eq!(path, [source.bytes(issue)]);
                    }
                    format!("{name} holds the mutable reference returned by {call}. You can read or write through {name}.")
                } else if self.returns.slices.contains(slot)
                    && self.returns.via_string.contains(origin)
                {
                    format!("{name} holds a slice of the String that {call}’s result refers to.")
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
        // An older installation may already have been blocked on
        // another owner. Its other loans can still be the ones rustc
        // names. Recover all competitors from issues on the paths.
        for (s, (_, _, owner, ..)) in headers {
            if let Some(c) = invalid.get_mut(owner) {
                for &site in self.issues.get(s).into_iter().flatten() {
                    let bytes = source.bytes(site);
                    if !self.exclusive.contains(&site)
                        && path.contains(&bytes)
                        && !c.shared.contains(&bytes)
                    {
                        c.shared.push(bytes);
                    }
                }
            }
        }
        let declaration = source.bytes(token);
        let annotation = self
            .types
            .get(slot)
            .filter(|_| !read && source.text[declaration.end..].trim_start().starts_with(';'))
            .map(|ty| (declaration, ty.as_str()));
        Question {
            spelling,
            read,
            exclusive,
            fixed,
            through: pointer.then_some(write),
            active,
            active_mut,
            active_shared,
            spent,
            invalid: invalid.into_values().collect(),
            moved_holder,
            may_be_empty,
            path,
            extension,
            self_conflict,
            annotation,
        }
    }
}
