//! One access can conflict with several issues, even on the same visit.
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

// Check every visit that supplies a printed cause at this obstacle.
// Different origins of an ordinary receipt must be disjoint. Two
// issues can coincide through required arguments of the same result.
// In that case the first issuing arrow on this visit takes priority.
// A later operand still needs its own separate compiler check.
fn alternatives<'a>(
    actual: &Actual,
    inputs: &'a [Bytes],
    printed: &[&Bytes],
    before: usize,
) -> Result<Vec<&'a Bytes>, &'static str> {
    let mut arrivals = BTreeMap::<u32, Vec<_>>::new();
    for site in printed {
        let visits = &actual[&site.start];
        assert!(!visits.is_empty());
        for &v in visits.keys() {
            arrivals.entry(v).or_default();
        }
    }
    let mut issues = Vec::new();
    for site in inputs.iter().filter(|s| s.end <= before) {
        let mut needed = false;
        for (&v, &track) in &actual[&site.start] {
            if let Some(visit) = arrivals.get_mut(&v) {
                visit.push((track, site.start));
                needed = true;
            }
        }
        if needed {
            issues.push(site);
        }
    }
    let mut first = BTreeSet::new();
    for mut visit in arrivals.into_values() {
        if visit.len() > 1 {
            visit.sort_unstable();
            if visit[0].0.is_none() {
                return Err("simultaneous issues outside a result");
            }
            if visit.windows(2).any(|w| w[0].0 == w[1].0) {
                return Err("tied issues");
            }
        }
        // Each visit must have its first conflict linked. The
        // merged list can start with a link justified by another
        // visit, even one that borrows this owner here too.
        let mut order = visit.iter().peekable();
        for site in printed {
            if order.peek().is_some_and(|(_, k)| *k == site.start) {
                order.next();
                first.insert(site.start);
            }
        }
        if order.len() == visit.len() {
            return Err("no visit with this first obstacle");
        }
    }
    for site in printed {
        if !issues.contains(site) || !first.remove(&site.start) {
            return Err("no visit with this first obstacle");
        }
    }
    issues.sort_unstable_by_key(|s| s.start);
    Ok(issues)
}

// The compiler may report an issue present on a different visit
// that has an earlier first conflict of its own. Every such visit
// must have that earlier pair in the same answer.
fn covered(
    actual: &Actual,
    causes: &[Conflict],
    other: &Bytes,
    chosen: &[&Bytes],
    before: usize,
) -> bool {
    let Some(visits) = actual.get(&other.start) else {
        return false;
    };
    !visits.is_empty()
        && visits.keys().all(|v| {
            !chosen
                .iter()
                .any(|issue| actual[&issue.start].contains_key(v))
                && causes.iter().flat_map(|cause| &cause.pairs).any(|p| {
                    p.site.end <= before
                        && actual
                            .get(&p.issue.start)
                            .is_some_and(|on| on.contains_key(v))
                })
        })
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
                let issues = indices.iter().map(|&i| &c.pairs[i]).collect::<Vec<_>>();
                let direct = indices
                    .iter()
                    .filter(|&&i| verified.contains(&(owner, i)))
                    .count();
                let mut printed: Vec<_> = issues.iter().map(|p| &p.issue).collect();
                if direct == 0 {
                    let prior = c.pairs.iter().enumerate().find(|(i, p)| {
                        verified.contains(&(owner, *i))
                            && p.site.end <= start
                            && at(report, &p.issue, false)
                    });
                    if let Some((_, p)) = prior {
                        printed.push(&p.issue);
                    } else {
                        // rustc can name another input of this owner,
                        // on visits already lost to an earlier obstacle.
                        let mut candidates = c.inputs.iter().filter(|s| at(report, s, false));
                        let other = candidates.next().expect("no corresponding input");
                        assert!(candidates.next().is_none() && other.end <= start);
                        assert!(
                            covered(&q.actual, &q.invalid, other, &printed, start),
                            "no earlier conflict on {} for {other:?} at {obstacle:?}",
                            q.spelling
                        );
                        printed.push(other);
                    }
                } else {
                    assert_eq!(direct, 1);
                }
                let possible = alternatives(&q.actual, &c.inputs, &printed, start).unwrap();
                let all: Vec<_> = possible
                    .iter()
                    .map(|s| Pair {
                        issue: (*s).clone(),
                        site: obstacle.clone(),
                        exclusive: c.exclusive_inputs.contains(&s.start),
                    })
                    .collect();
                let candidates: Vec<_> = all.iter().collect();
                let mut cited = candidates.iter().filter(|p| at(report, &p.issue, false));
                let original = cited.next().unwrap();
                assert!(cited.next().is_none());
                let action = Action::observed(report, self.edited, original.exclusive);
                let claim = action.claim(c, &obstacle);
                assert!(action != Action::End && c.actions.contains(&claim));
                for chosen in &issues {
                    assert!(candidates
                        .iter()
                        .any(|p| p.issue == chosen.issue && p.exclusive == chosen.exclusive));
                }
                reasons.insert((owner, claim));
                for selected in &candidates {
                    self.isolate(c, &candidates, selected, action);
                }
                verified.extend(indices.into_iter().map(|i| (owner, i)));
            }
        }
    }
}

#[test]
fn a_second_argument_cannot_replace_the_first() {
    // Both arguments of one call borrow a. Another call borrows a
    // just once. Trading the first two links preserves the visits
    // and would pass a test of the individual conflicts alone.
    let actual = BTreeMap::from([
        (10, BTreeMap::from([(0, Some(20))])),
        (12, BTreeMap::from([(0, Some(30))])),
        (31, BTreeMap::from([(1, Some(50))])),
    ]);
    let sites = [10..11, 12..13, 31..32];
    let [x, y, z] = sites.each_ref();
    assert_eq!(
        alternatives(&actual, &sites, &[x, z], 60).unwrap(),
        [x, y, z]
    );
    assert_eq!(
        alternatives(&actual, &sites, &[x, y, z], 60).unwrap(),
        [x, y, z]
    );
    assert_eq!(
        alternatives(&actual, &sites, &[y, x, z], 60),
        Err("no visit with this first obstacle")
    );
    assert_eq!(
        alternatives(&actual, &sites, &[y, z], 60),
        Err("no visit with this first obstacle")
    );
}

#[test]
fn a_common_input_can_be_first_on_only_one_visit() {
    // choose(p, &b) where p comes from either a or b.
    let actual = BTreeMap::from([
        (10, BTreeMap::from([(1, Some(20))])),
        (12, BTreeMap::from([(0, Some(30)), (1, Some(30))])),
    ]);
    let sites = [10..11, 12..13];
    let [earlier, common] = sites.each_ref();
    assert_eq!(
        alternatives(&actual, &sites, &[common, earlier], 60).unwrap(),
        [earlier, common]
    );
    for bad in [&[common][..], &[common, earlier, common][..]] {
        assert_eq!(
            alternatives(&actual, &sites, bad, 60),
            Err("no visit with this first obstacle")
        );
    }
}

#[test]
fn ordinary_alternatives_still_require_separate_visits() {
    let actual = BTreeMap::from([
        (10, BTreeMap::from([(0, None)])),
        (12, BTreeMap::from([(0, None), (1, None)])),
    ]);
    let sites = [10..11, 12..13];
    assert_eq!(
        alternatives(&actual, &sites, &sites.each_ref(), 60),
        Err("simultaneous issues outside a result")
    );
    let tied = BTreeMap::from([
        (10, BTreeMap::from([(0, Some(20))])),
        (12, BTreeMap::from([(0, Some(20)), (1, Some(40))])),
    ]);
    assert_eq!(
        alternatives(&tied, &sites, &sites.each_ref(), 60),
        Err("tied issues")
    );
}

#[test]
fn an_earlier_loss_must_cover_every_other_visit() {
    let mut actual = BTreeMap::from([
        (10, BTreeMap::from([(0, Some(20)), (1, Some(20))])),
        (12, BTreeMap::from([(0, Some(30)), (1, Some(30))])),
        (31, BTreeMap::from([(2, Some(50))])),
    ]);
    let other = 12..13;
    let selected = 31..32;
    let causes = [Conflict {
        pairs: vec![Pair {
            issue: 10..11,
            site: 40..41,
            exclusive: false,
        }],
        ..Conflict::default()
    }];
    assert!(covered(&actual, &causes, &other, &[&selected], 60));
    assert!(!covered(&actual, &causes, &other, &[&selected], 40));
    actual.get_mut(&10).unwrap().remove(&1);
    assert!(!covered(&actual, &causes, &other, &[&selected], 60));
    actual.get_mut(&10).unwrap().insert(1, Some(20));
    actual.get_mut(&31).unwrap().insert(1, Some(50));
    assert!(!covered(&actual, &causes, &other, &[&selected], 60));
}
