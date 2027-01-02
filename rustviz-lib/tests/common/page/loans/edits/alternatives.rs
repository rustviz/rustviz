//! A single access can conflict with mutually exclusive issues.
//! rustc's check_access_for_conflict stops at the first one.
//! Check the original error and every individual pair, including
//! the one which rustc chose on the original program.
use super::*;
use serde_json::Value;

fn at(e: &Value, site: &Bytes, primary: bool) -> bool {
    e["spans"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["is_primary"] == primary && covers(s, site))
}

fn primary(
    errors: &[Value],
    shift: impl Fn(usize) -> usize,
    predict: impl Fn(&Value) -> Option<String>,
) -> Vec<(String, usize, usize)> {
    let mut result = vec![];
    for e in errors {
        let Some(code) = predict(e) else { continue };
        let before = result.len();
        for s in e["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["is_primary"] == true)
        {
            let at = |k: &str| shift(s[k].as_u64().unwrap() as usize);
            result.push((code.to_owned(), at("byte_start"), at("byte_end")));
        }
        assert!(before < result.len());
    }
    result.sort_unstable();
    result
}

pub(super) struct Original<'a> {
    pub edited: &'a str,
    pub source: &'a str,
    pub offset: usize,
    pub stmt: &'a str,
    pub inserted: &'a Bytes,
    pub errors: &'a [Value],
}

impl Original<'_> {
    fn excluding(&self, remove: &[&Bytes]) -> (Vec<Value>, impl Fn(usize) -> usize, String) {
        // Keep the type and lookup. The independent place has no
        // relation to the lifetime of its operand. Compile only.
        let mut supply = String::from("__rv_independent");
        while self.source.contains(&supply) {
            supply.push('_');
        }
        let mut control = self.source.to_owned();
        let mut shifts = vec![];
        let mut before = self.offset;
        for &site in remove.iter().rev() {
            assert!(site.end <= before);
            before = site.start;
            let name = &self.source[site.clone()];
            let place =
                format!("(*{{fn {supply}<'a,T>(_:&T)-> &'a mut T{{loop{{}}}} {supply}(&{name})}})");
            control.replace_range(site.clone(), &place);
            shifts.push((site.end, place.len() - site.len()));
        }
        assert!(diagnostics(&control).unwrap().is_empty());
        let shift = move |i| {
            i + shifts
                .iter()
                .filter(|&&(end, _)| end <= i)
                .map(|p| p.1)
                .sum::<usize>()
        };
        control.insert_str(shift(self.offset), self.stmt);
        (diagnostics(&control).unwrap(), shift, control)
    }

    // An issue reaches the proposed use through the declaration
    // graph only. Keep every earlier demand for an actual witness.
    // Giving just this loan independent storage must delete exactly
    // the attributed errors and leave every other label intact.
    pub(super) fn additional(&self, issuer: &Bytes, reported: &BTreeSet<usize>) {
        assert!(!reported.is_empty());
        let (errors, shift, _) = self.excluding(&[issuer]);
        let labels = |e: &Value, position: &dyn Fn(usize) -> usize| {
            let mut list = e["spans"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    let at = |k: &str| position(s[k].as_u64().unwrap() as usize);
                    (
                        s["is_primary"] == true,
                        at("byte_start"),
                        at("byte_end"),
                        s["label"].to_string(),
                    )
                })
                .collect::<Vec<_>>();
            list.sort_unstable();
            (e["code"]["code"].to_string(), list)
        };
        let mut expected = self
            .errors
            .iter()
            .enumerate()
            .filter(|(i, _)| !reported.contains(i))
            .map(|(_, e)| labels(e, &shift))
            .collect::<Vec<_>>();
        let mut actual = errors.iter().map(|e| labels(e, &|i| i)).collect::<Vec<_>>();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected);
    }

    fn isolate(&self, c: &Conflict, alternatives: &[&Pair], selected: &Pair, action: Action) {
        let remove: Vec<_> = alternatives
            .iter()
            .filter(|p| p.issue != selected.issue)
            .collect();
        let sites: Vec<_> = remove.iter().map(|p| &p.issue).collect();
        let (errors, shift, control) = self.excluding(&sites);
        let moved = |s: &Bytes| shift(s.start)..shift(s.end);
        let issue = moved(&selected.issue);
        let conflict = moved(&selected.site);
        let later = moved(self.inserted);
        // Predict the complete list of primary spans and codes.
        // Only changing the mode of the issue cited by a diagnostic
        // can change its code. A read that objected to that very
        // issue earlier must disappear for a shared replacement.
        let code = |e: &Value| Some(e["code"]["code"].as_str().unwrap().to_owned());
        let expected = primary(self.errors, &shift, |e| {
            let mut previous = remove.iter().filter(|p| at(e, &p.issue, false));
            let Some(p) = previous.next() else {
                return code(e);
            };
            assert!(previous.next().is_none());
            if p.exclusive == selected.exclusive {
                return code(e);
            }
            let op = Action::observed(e, self.edited, p.exclusive);
            let hit = |w: &Pair| at(e, &w.site, true) && Action::target(e, self.edited, &w.site);
            assert!(c
                .pairs
                .iter()
                .any(|w| hit(w) && c.actions.contains(&op.claim(c, &w.site))));
            let first = |other: &Pair| c.pairs.iter().any(|w| w.issue == other.issue && hit(w));
            match op.code(selected.exclusive) {
                Some(new) => {
                    assert!(first(selected));
                    Some(new.to_owned())
                }
                None => {
                    assert!(first(p) && p.exclusive && !selected.exclusive);
                    assert!(matches!(op, Action::Read | Action::Shared));
                    assert!(e["spans"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|s| s["is_primary"] == true)
                        .all(|s| s["byte_end"].as_u64().unwrap() as usize <= selected.site.start));
                    None
                }
            }
        });
        assert_eq!(primary(&errors, |i| i, code), expected);
        let mut exact = 0;
        for e in &errors {
            if !at(e, &conflict, true) || !Action::target(e, &control, &conflict) {
                continue;
            }
            exact += 1;
            assert_eq!(e["code"]["code"], action.code(selected.exclusive).unwrap());
            assert!(at(e, &issue, false));
            assert!(e["spans"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["is_primary"] == false
                    && covers(s, &later)
                    && s["label"]
                        .as_str()
                        .is_some_and(|l| l.contains("later used"))));
        }
        assert_eq!(exact, 1);
    }

    pub(super) fn check(
        &self,
        q: &Question<'_>,
        verified: &mut BTreeSet<(usize, usize)>,
        reasons: &mut BTreeSet<(usize, Action)>,
    ) {
        for (owner, c) in q.invalid.iter().enumerate() {
            let mut groups = BTreeMap::<_, Vec<usize>>::new();
            for (i, p) in c.pairs.iter().enumerate() {
                groups
                    .entry((p.site.start, p.site.end))
                    .or_default()
                    .push(i);
            }
            for ((start, end), indices) in groups {
                if indices.len() == 1 && verified.contains(&(owner, indices[0])) {
                    continue;
                }
                assert!(end <= self.offset && !q.extension);
                let obstacle = start..end;
                let mut reported = self.errors.iter().filter(|e| {
                    at(e, &obstacle, true) && Action::target(e, self.edited, &obstacle)
                });
                let report = reported
                    .next()
                    .expect("no diagnostic at the claimed conflict");
                assert!(reported.next().is_none());
                let mut issues = indices.iter().map(|&i| &c.pairs[i]).collect::<Vec<_>>();
                let direct = indices
                    .iter()
                    .filter(|&&i| verified.contains(&(owner, i)))
                    .count();
                if direct == 0 {
                    // The issue rustc chose may already have met its
                    // first conflict at a read before this operation.
                    // Require the original evidence of that earlier
                    // conflict and include its issue in the controls.
                    let prior = c
                        .pairs
                        .iter()
                        .enumerate()
                        .find(|(i, p)| {
                            verified.contains(&(owner, *i))
                                && p.site.end <= start
                                && at(report, &p.issue, false)
                        })
                        .expect("neither a first nor a repeated conflict");
                    issues.push(prior.1);
                } else {
                    assert_eq!(direct, 1);
                }
                issues.sort_unstable_by_key(|p| p.issue.start);
                let mut seen = 0;
                for p in &issues {
                    assert!(p.issue.end <= start);
                    let w = q.actual[&p.issue.start];
                    assert_ne!(w, 0);
                    assert_eq!(seen & w, 0, "simultaneous loans");
                    seen |= w;
                }
                let mut cited = issues.iter().filter(|p| at(report, &p.issue, false));
                let original = cited.next().unwrap();
                assert!(cited.next().is_none());
                let action = Action::observed(report, self.edited, original.exclusive);
                let claim = action.claim(c, &obstacle);
                assert!(action != Action::End && c.actions.contains(&claim));
                for i in indices {
                    self.isolate(c, &issues, &c.pairs[i], action);
                    verified.insert((owner, i));
                    reasons.insert((owner, claim));
                }
            }
        }
    }
}
