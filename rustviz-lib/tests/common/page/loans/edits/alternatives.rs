//! A single access can conflict with mutually exclusive issues.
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

pub(super) struct Original<'a> {
    pub source: &'a str,
    pub offset: usize,
    pub stmt: &'a str,
    pub inserted: &'a Bytes,
    pub errors: &'a [Value],
}

impl Original<'_> {
    fn excluding(&self, remove: &[&Bytes]) -> (Vec<Value>, impl Fn(usize) -> usize) {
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
        (diagnostics(&control).unwrap(), shift)
    }

    // An issue reaches the proposed use through the declaration
    // graph only. Keep every earlier demand for an actual witness.
    // Giving just this loan independent storage must delete exactly
    // the attributed errors and leave every other label intact.
    pub(super) fn additional(&self, issuer: &Bytes, reported: &BTreeSet<usize>) {
        assert!(!reported.is_empty());
        let (errors, shift) = self.excluding(&[issuer]);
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

    fn isolate(&self, issues: &[&Bytes], selected: &Bytes, obstacle: &Bytes, code: &str) {
        assert!(issues.iter().all(|s| s.end <= obstacle.start));
        let remove: Vec<_> = issues.iter().copied().filter(|&i| i != selected).collect();
        let (errors, shift) = self.excluding(&remove);
        let moved = |s: &Bytes| shift(s.start)..shift(s.end);
        let issue = moved(selected);
        let conflict = moved(obstacle);
        let later = moved(self.inserted);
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
                let mut issues: Vec<_> = indices.iter().map(|&i| &c.pairs[i].0).collect();
                issues.sort_unstable_by_key(|s| s.start);
                let mut seen = 0;
                for s in &issues {
                    let w = q.actual[&s.start];
                    assert_ne!(w, 0);
                    assert_eq!(seen & w, 0, "simultaneous loans");
                    seen |= w;
                }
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
                for i in indices {
                    self.isolate(&issues, &c.pairs[i].0, &obstacle, code);
                    verified.insert((owner, i));
                }
            }
        }
    }
}
