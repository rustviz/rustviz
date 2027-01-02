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
        first.insert(visit[0].1);
    }
    for site in printed {
        if !issues.contains(site) || !first.contains(&site.start) {
            return Err("no visit with this first obstacle");
        }
    }
    issues.sort_unstable_by_key(|s| s.start);
    Ok(issues)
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

    /// A shared input to a declaration can conceal the shared
    /// receipt which actually arrives. The intervening shared
    /// borrows are compatible. Recover them on the same place
    /// before this obstacle using the declaration graph.
    pub(super) fn earlier_shared(
        &self,
        source: &Source<'_>,
        q: &Question<'_>,
        first: &Bytes,
        reported: &BTreeSet<usize>,
    ) -> Option<(usize, usize, Action)> {
        use super::super::super::dates::shared_input;
        if q.extension || reported.len() != 1 || !q.demanded.contains(first) {
            return None;
        }
        let report = &self.errors[*reported.first().unwrap()];
        let mut printed = q
            .invalid
            .iter()
            .enumerate()
            .flat_map(|(owner, c)| c.pairs.iter().enumerate().map(move |(k, p)| (owner, k, p)))
            .filter(|(_, _, p)| {
                p.site.end <= self.offset && Action::target(report, self.edited, &p.site)
            });
        let (owner, k, p) = printed.next()?;
        if p.exclusive || printed.next().is_some() || p.issue.start < first.end {
            return None;
        }
        let primary = shared_input(source, first)?;
        assert!(at(report, &primary, false));
        let sites = q
            .loans
            .issues
            .values()
            .find(|sites| sites.iter().any(|t| source.issue_span(*t) == *first))?;
        let mut contenders = BTreeMap::new();
        for t in sites {
            let issue = source.issue_span(*t);
            if issue.end <= p.site.start
                && (q.demanded.contains(&issue) || issue == p.issue)
                && q.loans.arms.intersect(issue.start, q.ways) != 0
            {
                if q.loans.exclusive.contains(t) {
                    return None;
                }
                let full = shared_input(source, &issue)?;
                contenders.insert(issue.start, (issue, full));
            }
        }
        let list: Vec<_> = contenders.into_values().collect();
        let inputs: Vec<_> = list.iter().map(|(site, _)| site).collect();
        if inputs.first() != Some(&first) || !inputs.contains(&&p.issue) {
            return None;
        }
        // Require both the prefix order and each input on its
        // own. No change of obstacle, use or label is allowed.
        // In particular the actually printed pair must produce
        // a full diagnostic when it is the sole survivor.
        for (i, (_, range)) in list.iter().enumerate() {
            let mut alone = inputs.clone();
            alone.remove(i);
            if i == 0 {
                self.after_exclusion(&alone, &BTreeSet::new(), None);
            } else {
                self.after_exclusion(&inputs[..i], reported, Some(range.clone()));
                if alone.len() != i {
                    self.after_exclusion(&alone, reported, Some(range.clone()))
                }
            }
        }
        self.after_exclusion(&inputs, reported, None);
        Some((
            owner,
            k,
            q.check_pair(source, self.edited, report, owner, k),
        ))
    }

    // Removing the first issue can change which loan rustc
    // reports first. Determine all successors before changing the
    // program. Each must itself be the obstacle of an existing
    // diagnostic on this same issue. No extra error is allowed.
    pub(super) fn additional(
        &self,
        issuers: &[&Bytes],
        reported: &BTreeSet<usize>,
        candidates: &[Bytes],
    ) {
        assert!(!issuers.is_empty() && !reported.is_empty());
        let mut next = Vec::new();
        for &i in reported {
            let e = &self.errors[i];
            if e["code"]["code"] != "E0499" {
                continue;
            }
            for span in e["spans"].as_array().unwrap() {
                if span["is_primary"] != true {
                    continue;
                }
                let mut choices = candidates.iter().filter(|s| covers(span, s));
                if let Some(operand) = choices.next() {
                    assert!(choices.next().is_none());
                    let at = |k: &str| span[k].as_u64().unwrap() as usize;
                    let full = at("byte_start")..at("byte_end");
                    next.push((operand, full));
                }
            }
        }
        next.sort_by_key(|(s, _)| s.start);
        // Mask the prefix, first the reported issue by itself
        // and finally every competing issue. The last comparison
        // must have lost exactly the specified diagnostics.
        let mut remove = issuers.to_vec();
        for (operand, full) in next {
            assert_eq!(issuers.len(), 1);
            assert!(remove.last().unwrap().end <= full.start && full.end <= self.offset);
            self.after_exclusion(&remove, reported, Some(full));
            remove.push(operand);
        }
        self.after_exclusion(&remove, reported, None);
    }

    fn after_exclusion(&self, remove: &[&Bytes], reported: &BTreeSet<usize>, next: Option<Bytes>) {
        let (errors, shift, _) = self.excluding(remove);
        let labels = |e: &Value, position: &dyn Fn(usize) -> usize, charge: Option<&Bytes>| {
            let mut changed = 0;
            let mut list = e["spans"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| {
                    let at = |k: &str| s[k].as_u64().unwrap() as usize;
                    let mut site = at("byte_start")..at("byte_end");
                    if let Some(replace) = charge {
                        if s["is_primary"] == false && covers(s, remove[0]) {
                            site = replace.clone();
                            changed += 1;
                        }
                    }
                    (
                        s["is_primary"] == true,
                        position(site.start),
                        position(site.end),
                        s["label"].to_string(),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(changed, usize::from(charge.is_some()));
            list.sort_unstable();
            (e["code"]["code"].to_string(), list)
        };
        let mut expected = Vec::new();
        for (i, e) in self.errors.iter().enumerate() {
            let charge = if reported.contains(&i) {
                let Some(ref other) = next else {
                    continue;
                };
                // This site's own conflict and every earlier
                // one disappear. Later conflicts must cite this
                // loan, with every other label unchanged.
                let mut primary = e["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|s| s["is_primary"] == true);
                let site = primary.next().unwrap();
                assert!(primary.next().is_none());
                if site["byte_end"].as_u64().unwrap() as usize <= other.end {
                    continue;
                }
                assert!(other.end <= site["byte_start"].as_u64().unwrap() as usize);
                Some(other)
            } else {
                None
            };
            expected.push(labels(e, &shift, charge));
        }
        let mut actual = errors
            .iter()
            .map(|e| labels(e, &|i| i, None))
            .collect::<Vec<_>>();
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
        // An earlier objection to the excluded loan cannot be
        // supplied by a loan issued after that obstacle. Among
        // competing earlier issues only a mode change can change
        // the code. A read or shared borrow can then be allowed.
        let code = |e: &Value| Some(e["code"]["code"].as_str().unwrap().to_owned());
        let expected = primary(self.errors, &shift, |e| {
            let mut previous = remove.iter().filter(|p| at(e, &p.issue, false));
            let Some(p) = previous.next() else {
                return code(e);
            };
            assert!(previous.next().is_none());
            if e["spans"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| s["is_primary"] == true)
                .all(|s| s["byte_end"].as_u64().unwrap() as usize <= selected.issue.start)
            {
                // The original report must point at the insertion,
                // and the excluded issue must precede this obstacle.
                assert!(e["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["is_primary"] == false
                        && covers(s, self.inserted)
                        && s["label"]
                            .as_str()
                            .is_some_and(|l| l.contains("later used"))));
                assert!(e["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["is_primary"] == true
                        && s["byte_start"].as_u64().unwrap() as usize >= p.issue.end));
                return None;
            }
            if p.exclusive == selected.exclusive {
                return code(e);
            }
            let op = Action::observed(e, self.edited, p.exclusive);
            let hit = |w: &Pair| Action::target(e, self.edited, &w.site);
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
            if !Action::target(e, &control, &conflict) {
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
                let mut reported = self
                    .errors
                    .iter()
                    .filter(|e| Action::target(e, self.edited, &obstacle));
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
                // More than one input can keep the same object borrowed.
                // Preserve this visit's first issue in the printed reason.
                // Isolate every contributing input at the same obstacle.
                let printed: Vec<_> = issues.iter().map(|p| &p.issue).collect();
                let possible = alternatives(&q.actual, &c.inputs[&start], &printed, start).unwrap();
                let all: Vec<_> = possible
                    .iter()
                    .map(|s| Pair {
                        issue: (*s).clone(),
                        site: obstacle.clone(),
                        exclusive: c.exclusive_inputs.contains(&s.start),
                    })
                    .collect();
                let candidates: Vec<_> = all.iter().collect();
                let mut cited = issues.iter().filter(|p| at(report, &p.issue, false));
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
        alternatives(&actual, &sites, &[y, z], 60),
        Err("no visit with this first obstacle")
    );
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
