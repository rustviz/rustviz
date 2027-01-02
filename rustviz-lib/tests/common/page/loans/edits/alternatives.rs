//! One access can conflict with several issues, even on the same visit.
//! rustc's check_access_for_conflict stops at the first one.
//! Check the original error and every individual pair, including
//! the one which rustc chose on the original program.
use super::*;
use serde_json::Value;

fn primary(errors: &[Value], shift: impl Fn(usize) -> usize) -> Vec<(String, usize, usize)> {
    let mut result = vec![];
    for e in errors {
        let code = e["code"]["code"].as_str().unwrap();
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
    pub source: &'a str,
    pub offset: usize,
    pub stmt: &'a str,
    pub inserted: &'a Bytes,
    pub errors: &'a [Value],
}

impl Original<'_> {
    fn isolate(&self, issues: &[&Bytes], selected: &Bytes, obstacle: &Bytes, code: &str) {
        // Keep the type and lookup. The independent place has no
        // relation to the lifetime of its operand. Compile only.
        let mut supply = String::from("__rv_independent");
        while self.source.contains(&supply) {
            supply.push('_');
        }
        let mut control = self.source.to_owned();
        let mut shifts = vec![];
        let mut before = obstacle.start;
        for &site in issues.iter().rev() {
            assert!(site.end <= before);
            before = site.start;
            if site == selected {
                continue;
            }
            let name = &self.source[site.clone()];
            let place =
                format!("(*{{fn {supply}<'a,T>(_:&T)-> &'a mut T{{loop{{}}}} {supply}(&{name})}})");
            control.replace_range(site.clone(), &place);
            shifts.push((site.end, place.len() - site.len()));
        }
        assert!(diagnostics(&control).unwrap().is_empty());
        let shift = |i| {
            i + shifts
                .iter()
                .filter(|&&(end, _)| end <= i)
                .map(|p| p.1)
                .sum::<usize>()
        };
        let moved = |s: &Bytes| shift(s.start)..shift(s.end);
        let issue = moved(selected);
        let conflict = moved(obstacle);
        let later = moved(self.inserted);
        control.insert_str(shift(self.offset), self.stmt);
        let errors = diagnostics(&control).unwrap();
        // The complete list of original primary diagnostics must
        // survive, with the same codes at the same tokens.
        assert_eq!(primary(&errors, |i| i), primary(self.errors, shift));
        let mut exact = 0;
        for e in &errors {
            let spans = e["spans"].as_array().unwrap();
            if !spans
                .iter()
                .any(|s| s["is_primary"] == true && covers(s, &conflict))
            {
                continue;
            }
            exact += 1;
            assert_eq!(e["code"]["code"], code);
            assert!(spans
                .iter()
                .any(|s| s["is_primary"] == false && covers(s, &issue)));
            assert!(spans.iter().any(|s| s["is_primary"] == false
                && covers(s, &later)
                && s["label"]
                    .as_str()
                    .is_some_and(|l| l.contains("later used"))));
        }
        assert_eq!(exact, 1);
    }

    pub(super) fn check(&self, q: &Question<'_>, verified: &mut BTreeSet<(usize, usize)>) {
        for (owner, c) in q.invalid.iter().enumerate() {
            let mut groups = BTreeMap::<_, Vec<usize>>::new();
            for (i, (_, place)) in c.pairs.iter().enumerate() {
                groups.entry((place.start, place.end)).or_default().push(i);
            }
            for ((start, end), indices) in groups {
                if indices.len() == 1 {
                    continue;
                }
                assert!(end <= self.offset && !q.extension);
                let obstacle = start..end;
                let printed: Vec<_> = indices.iter().map(|&i| &c.pairs[i].0).collect();
                let issues = alternatives(&q.actual, &c.inputs, &printed, start).unwrap();
                // Demand an original diagnostic for this obstruction
                // and one of this group's actual issuing occurrences.
                assert_eq!(
                    indices
                        .iter()
                        .filter(|&&i| verified.contains(&(owner, i)))
                        .count(),
                    1
                );
                let mut reported = self.errors.iter().filter(|e| {
                    e["spans"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|s| s["is_primary"] == true && covers(s, &obstacle))
                });
                let code = reported.next().unwrap()["code"]["code"].as_str().unwrap();
                assert!(reported.next().is_none() && c.codes.contains(code) && code != "E0597");
                for selected in &issues {
                    self.isolate(&issues, selected, &obstacle, code);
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
