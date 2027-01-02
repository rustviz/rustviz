//! One diagnostic can use two written acts. Recover the scope of
//! each from the labelled legs and the source, independently of
//! both the choice of diagnostic and the grammar in the plugin.
use super::*;

fn arrivals(mark: Node<'_, '_>) -> u64 {
    if mark.has_attribute("data-rv-ways") {
        mask(mark, "data-rv-ways")
    } else {
        1
    }
}

struct Leg {
    test: usize,
    body: Bytes,
    ways: u64,
    matched: bool,
}

pub(in crate::common::page) struct Arms(Vec<Leg>);

impl Arms {
    pub(in crate::common::page) fn read(group: Node<'_, '_>, source: &Source<'_>) -> Self {
        let mut choices = BTreeMap::new();
        for leg in group
            .children()
            .filter(|m| m.attribute("data-rv-kind") == Some("leg"))
        {
            let d = caption(leg, source);
            let key = &d.items[0].fact["Way"];
            let at = key[0].as_u64().unwrap() as usize;
            let ordinal = key[1].as_u64().unwrap() as usize;
            let ways = arrivals(leg);
            assert_eq!(*choices.entry((at, ordinal)).or_insert(ways), ways);
        }
        Self(
            choices
                .into_iter()
                .map(|((test, i), ways)| {
                    let (body, matched) = dates::arm(source, test, i);
                    Leg {
                        test,
                        body,
                        ways,
                        matched,
                    }
                })
                .collect(),
        )
    }

    fn on(&self, source: &Source<'_>, site: Token, ways: u64) -> u64 {
        self.reaching(source.bytes(site).start, ways)
    }

    pub(in crate::common::page) fn reaching(&self, byte: usize, ways: u64) -> u64 {
        self.0
            .iter()
            .filter(|leg| leg.body.contains(&byte))
            .fold(ways, |s, leg| s & leg.ways)
    }

    // "Otherwise" separates exactly two visits. Both must
    // have been through the cited move for an assertion that
    // it happened and only the replacement is uncertain.
    pub(super) fn opposite(
        &self,
        source: &Source<'_>,
        mark: Node<'_, '_>,
        name: &str,
        site: Token,
        sentence: &str,
    ) {
        let ways = arrivals(mark);
        let runs = self.on(source, site, ways);
        assert_eq!(ways.count_ones(), 2);
        assert_ne!(runs, 0);
        let date = site[0];
        let first = if runs == ways {
            format!("{name} moved on L{date} and may not have a new value,")
        } else {
            format!("{name} may have moved on L{date},")
        };
        assert!(sentence.starts_with(&first), "{sentence}");
    }

    fn other(&self, source: &Source<'_>, at: Token, ways: u64) -> &Leg {
        let byte = source.bytes(at).start;
        let mut found = self.0.iter().filter(|arm| {
            arm.body.contains(&byte)
                && arm.ways & ways == 0
                && self
                    .0
                    .iter()
                    .any(|s| s.test == arm.test && s.ways & ways == ways)
        });
        let leg = found.next().expect("no separating choice");
        assert!(found.next().is_none());
        leg
    }

    // A single bare date requires all arrivals. The clause
    // beginning with “where” has its own subject and domain.
    pub(super) fn read_example(
        &self,
        source: &Source<'_>,
        mark: Node<'_, '_>,
        sentence: &str,
        name: &str,
        place: &str,
        site: Token,
        mutable: bool,
        others: &[Token],
    ) -> Option<(Action, usize)> {
        let ways = arrivals(mark);
        let first = self.on(source, site, ways);
        assert_ne!(first, 0);
        let (prefix, explanation) = sentence.split_once(&format!("Using {name} ")).unwrap();
        let mut previous = prefix.trim_end_matches(". ").rsplit(". ");
        let indirect = format!("what {place} points to");
        let different = explanation.starts_with("here ");
        let end = if different { ". So" } else { ", so" };
        let (why, rest) = explanation
            .split_once(&format!("{end} you can’t use {name} here."))
            .unwrap();
        assert!(rest.is_empty() || rest == format!(" You can reassign {name}."));

        let mut conflict = None;
        let mut returning = false;
        if different {
            let at = others[0];
            let leg = self.other(source, at, ways);
            let set = self.on(source, at, leg.ways);
            assert_ne!(set, 0);
            let (start, where_) = why.split_once(", where ").unwrap();
            let (modal, part) = start
                .strip_prefix("here ")
                .unwrap()
                .split_once(" also keep ")
                .unwrap();
            assert!(matches!(modal, "would" | "could"));
            // The whole path relation is checked before publication.
            // A missing issue rules out "would" even on the panels
            // alone. A sole visit to the obstacle rules out "could".
            if self.on(source, site, set) != set {
                assert_eq!(modal, "could");
            }
            if set.is_power_of_two() {
                assert_eq!(modal, "would");
            }
            let location = if leg.matched {
                "another arm"
            } else {
                "the other branch"
            };
            let what = part.strip_suffix(&format!(" in {location}")).unwrap();
            if first == ways {
                let who = what.strip_suffix(" borrowed").unwrap();
                assert!(who == indirect || who == place);
            } else {
                assert_eq!(what, "that borrow alive");
            }
            let line = dates::end(source, at);
            let (action, _) = clause(where_, place, line, set != leg.ways);
            conflict = Some((action, line));
        } else {
            let why = why.strip_prefix("would ").unwrap();
            let (issue, second) = if let Some(issue) = why.strip_prefix("conflict with ") {
                returning = true;
                (issue, None)
            } else if why == "make those two borrows conflict" {
                ("that borrow", Some("those two borrows"))
            } else {
                let (left, right) = why
                    .strip_prefix("make ")
                    .unwrap()
                    .split_once(" conflict with ")
                    .unwrap();
                (left, Some(right))
            };
            if first == ways {
                let kind = if mutable { "mutable" } else { "immutable" };
                let cited = issue
                    .strip_prefix(&format!("the {kind} borrow of "))
                    .unwrap()
                    .strip_suffix(&format!(" on L{}", site[0]))
                    .unwrap();
                assert!(cited == indirect || !returning && cited == place);
            } else {
                assert_eq!(issue, "that borrow");
            }
            if let Some(object) = second {
                let at = others[0];
                let enacted = self.on(source, at, ways);
                assert_ne!(enacted, 0, "{sentence}");
                let line = dates::end(source, at);
                let action = if enacted == ways {
                    let event = object
                        .strip_prefix("the ")
                        .unwrap()
                        .strip_suffix(&format!(" on L{line}"))
                        .unwrap();
                    match event {
                        "move" => Action::Move,
                        "assignment" => Action::Assign,
                        "end of the scope" => Action::End,
                        "read" => Action::Read,
                        "immutable borrow" | "call, which ends" => Action::Shared,
                        "reservation" if mutable => Action::Mutable,
                        "call" if !mutable => Action::Mutable,
                        "mutable borrow" => Action::Mutable,
                        "update" => Action::Update,
                        _ => panic!("unrecognized conflict: {sentence}"),
                    }
                } else {
                    let (action, event) = clause(previous.next().unwrap(), place, line, true);
                    if first == ways {
                        assert_eq!(object, "that");
                    } else if event == "borrow" {
                        assert_eq!(object, "those two borrows");
                    } else {
                        assert_eq!(object, format!("that {event}"));
                    }
                    action
                };
                conflict = Some((action, line));
            }
        }
        if first != ways {
            let how = if mutable { "mutably" } else { "immutably" };
            let who = previous
                .next()
                .unwrap()
                .strip_suffix(&format!(" may have been borrowed {how} on L{}", site[0]))
                .unwrap();
            assert!(who == format!("What {place} points to") || !returning && who == place);
        }
        conflict
    }
}

// Recover the kind of the later action even when the next
// sentence refers to it simply as “that”.
fn clause(text: &str, place: &str, line: usize, uncertain: bool) -> (Action, &'static str) {
    let part = text.strip_suffix(&format!(" on L{line}")).unwrap();
    let indirect = format!("what {place} points to");
    if let Some((reserve, target)) = part.split_once(" a mutable borrow of ") {
        assert!(target == place || target == indirect);
        assert!(matches!(
            reserve,
            "Rust may reserve" | "Rust may have reserved" | "Rust reserves"
        ));
        assert_eq!(reserve.contains(" may "), uncertain);
        return (Action::Mutable, "reservation");
    }
    let (who, verb) = part
        .split_once(if uncertain { " may " } else { " " })
        .unwrap();
    let verb = if uncertain {
        assert!(who == place || who == indirect || who == format!("What {place} points to"));
        verb
    } else {
        part.strip_prefix(&format!("{indirect} "))
            .or_else(|| part.strip_prefix(&format!("{place} ")))
            .unwrap()
    };
    match (verb, uncertain) {
        ("move" | "have moved", true) | ("moves", false) => return (Action::Move, "move"),
        ("go out of scope" | "have gone out of scope", true) | ("goes out of scope", false) => {
            return (Action::End, "end of the scope")
        }
        _ => (),
    }
    let done = if uncertain {
        verb.strip_prefix("have been ")
            .or_else(|| verb.strip_prefix("be "))
            .unwrap()
    } else {
        verb.strip_prefix("is ").unwrap()
    };
    match done {
        "reassigned" => (Action::Assign, "assignment"),
        "read" => (Action::Read, "read"),
        "updated" => (Action::Update, "update"),
        "borrowed immutably" => (Action::Shared, "borrow"),
        "borrowed mutably" => (Action::Mutable, "borrow"),
        "borrowed mutably by the call" => (Action::Mutable, "call"),
        "borrowed immutably by the call that ended"
        | "borrowed immutably by the call that ends" => (Action::Shared, "call"),
        other
            if other.starts_with("borrowed mutably once ")
                && (other.ends_with("’s arguments were ready,")
                    || other.ends_with("’s arguments are ready,")) =>
        {
            (Action::Mutable, "call")
        }
        _ => panic!("no action in {text}"),
    }
}
