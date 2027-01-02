//! Recover the issuing sites from the marks, separately for each
//! visit. The set of possible lifetime predecessors is larger. A
//! proposed use may require a loan through an edge on another arm.
use super::*;

mod edits;

type Token = [usize; 3];
type Headers<'a> = BTreeMap<&'a str, (usize, &'a str, Token, bool, bool, bool)>;

pub(super) type Suppliers<'a> = BTreeMap<(&'a str, u32), BTreeMap<usize, Supply<'a>>>;

#[derive(Clone, Copy)]
pub(super) struct Supply<'a> {
    pub at: usize,
    pub from: &'a str,
    pub issue: Option<Token>,
}

pub(super) struct Loans<'a> {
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
    codes: BTreeSet<&'static str>,
    pairs: Vec<(Bytes, Bytes)>,
    line: Option<usize>,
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
            (
                " was borrowed immutably by the call that ended on L",
                " been borrowed immutably by the call that ended on L",
                "E0502",
            ),
        ];
        for text in sentence.split(". ") {
            // Conjuncts divide at dates, never at the comma between
            // an activation and its date. Disjunctions within a single
            // reason are read together.
            let mut rest = text.split_once(", so ").map_or(text, |(p, _)| p);
            let mut prior = None;
            while !rest.is_empty() {
                // A comma after a date also occurs before “or”.
                // A series of subjects always has a final “and”.
                let boundary = rest.match_indices(" on L").find_map(|(n, _)| {
                    if !rest.contains(" and ") {
                        return None;
                    }
                    let tail = rest[n + 5..].trim_start_matches(|c: char| c.is_ascii_digit());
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
                    if last.is_none() && !phrase.contains("’s arguments were ready, on L") {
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
            "immutable borrow" | "call, which ends" => "E0502",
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
    transfer: Option<Bytes>,
    invalid: Vec<Conflict>,
    moved_pointer: bool,
    pub may_be_empty: bool,
    // A rejected use can impose additional constraints even if
    // checking initialization already fails.
    path: Vec<Bytes>,
    // Excluded from the evidence for a past loss. Only an
    // additional diagnostic on the edited program may use one.
    other_inputs: Vec<Bytes>,
    actual: BTreeMap<usize, u64>,
    extension: bool,
    self_conflict: Option<Bytes>,
    annotation: Option<(Bytes, &'a str)>,
}

#[derive(Default)]
struct Origins<'a> {
    path: Vec<Bytes>,
    actual: BTreeMap<usize, u64>,
    heads: BTreeSet<Token>,
    owners: BTreeSet<&'a str>,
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
                    // A parameter or an unnamed result.
                    assert!(origin.is_none());
                    break;
                }
                if let Some(at) = origin {
                    head.get_or_insert(at);
                    let site = source.bytes(at);
                    *result.actual.entry(site.start).or_default() |= 1u64 << visit;
                    if !result.path.contains(&site) {
                        result.path.push(site);
                    }
                }
                holder = from;
            }
            if let Some(at) = head {
                result.heads.insert(at);
                result.owners.insert(holder);
            }
        }
        result
    }

    // Lifetime inclusion relates declarations, even across two
    // assignments with a move in between. Stop at ground types.
    fn predecessors(
        &self,
        source: &Source<'_>,
        slot: &'a str,
        headers: &Headers<'_>,
    ) -> Vec<Bytes> {
        let mut result = Vec::new();
        let mut seen = BTreeSet::new();
        let mut stack = vec![slot];
        while let Some(destination) = stack.pop() {
            if seen.insert(destination) {
                for (&(to, _), supplies) in &self.suppliers {
                    if to != destination {
                        continue;
                    }
                    for &Supply { from, issue, .. } in supplies.values() {
                        if headers.get(from).is_some_and(|h| h.3) {
                            stack.push(from);
                        }
                        if let Some(at) = issue {
                            let bytes = source.bytes(at);
                            if !result.contains(&bytes) {
                                result.push(bytes);
                            }
                        }
                    }
                }
            }
        }
        result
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
        // “was borrowed ... by the call” explains a past conflict.
        // Only a present holder needs an issue on this column.
        let present = |claim: &str| {
            sentence.match_indices(claim).any(|(at, _)| {
                [" is", " may be", " is still", " may still be"]
                    .iter()
                    .any(|verb| sentence[..at].ends_with(verb))
            })
        };
        let active_mut = present(" borrowed mutably by ")
            || present(" borrowed mutably through ")
            || present(" borrowed mutably for ");
        let active_shared =
            present(" borrowed immutably by ") || present(" borrowed immutably for ");
        let reserved = sentence.contains(" has reserved a mutable borrow of ");
        let mut active = Vec::new();
        if active_shared || reserved || active_mut {
            assert!(details.pieces.len() >= 2);
            let conditional = sentence.contains(" may be borrowed ")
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
        let moved_pointer = pointer && moved;
        let mut spent = vec![];
        // Use item indices so a second first conflict can name
        // the *same* issue again. The ranges themselves are unique.
        let links: Vec<_> = item
            .pieces
            .iter()
            .map(|&n| {
                let [site] = details.pieces[n - 1][..] else {
                    panic!("long link in {sentence}")
                };
                site
            })
            .collect();
        assert_eq!(links[0], token);
        let premises = &links[1 + usize::from(other.is_some())..];
        let extension = sentence.contains(&format!("Using {name} would "));
        let mut self_conflict = None;
        let mut invalid = BTreeMap::<Token, Conflict>::new();
        let issuer = |owner: Token, site: Token| {
            headers.iter().find_map(|(s, (_, label, declaration, ..))| {
                (*declaration == owner && self.issues.get(s).is_some_and(|u| u.contains(&site)))
                    .then_some(*label)
            })
        };
        if extension {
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
            );
            path = self.predecessors(source, slot, headers);
            let issued = source.bytes(*site);
            assert!(path.contains(&issued), "unrelated issue: {sentence}");
            if sentence.contains(&format!("Using {name} would conflict with the ")) {
                assert!(mutable && *owner == token);
                assert!(sentence.contains(&format!("Using {name} would conflict with the mutable borrow of what {name} points to on L{}",site[0])));
                self_conflict = Some(issued);
            } else {
                let c = invalid.entry(*owner).or_default();
                c.future(sentence, mutable);
                if !branching {
                    let (_, conflict) = sentence.split_once(" conflict with the ").unwrap();
                    c.line = super::dates::number_in(conflict);
                }
                c.pairs.push((issued, source.bytes(rest[0])));
            }
        } else if reference && !read {
            for triple in premises.chunks_exact(3) {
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
                let issued = source.bytes(*site);
                assert!(path.contains(&issued), "unrelated issue: {sentence}");
                let c = invalid.entry(*owner).or_default();
                c.codes.extend(claims.codes);
                let pair = (issued, source.bytes(*obstruction));
                assert!(!c.pairs.contains(&pair));
                if !branching {
                    c.line = super::dates::number_in(sentence);
                }
                c.pairs.push(pair);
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
            } else if moved_pointer {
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
        if object {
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
        let declaration = source.bytes(token);
        let annotation = self
            .types
            .get(slot)
            .filter(|_| !read && source.text[declaration.end..].trim_start().starts_with(';'))
            .map(|ty| (declaration, ty.as_str()));
        let other_inputs = if !extension && (!invalid.is_empty() || moved_pointer) {
            let mut all = self.predecessors(source, slot, headers);
            assert!(path.iter().all(|p| all.contains(p)));
            all.retain(|p| !path.contains(p));
            all
        } else {
            vec![]
        };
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
            transfer,
            invalid: invalid.into_values().collect(),
            moved_pointer,
            may_be_empty,
            path,
            other_inputs,
            actual: origins.actual,
            extension,
            self_conflict,
            annotation,
        }
    }
}
