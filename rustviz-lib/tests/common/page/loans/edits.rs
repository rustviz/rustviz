//! Check the errors of inserting each advertised use in a fresh
//! copy of the original program. Every first conflict needs both
//! ends of an actual compiler diagnostic.
use super::*;

fn covers(span: &serde_json::Value, at: &Bytes) -> bool {
    let n = |k: &str| span[k].as_u64().unwrap() as usize;
    n("byte_start") <= at.start && n("byte_end") >= at.end
}

// Rustc can report just one of several immutable borrows of the
// same owner at one conflicting operation. Keep the original test
// and isolate each further issue by changing only the competing
// receivers. The helper supplies a fresh place of the same type.
fn isolated(
    source: &Source<'_>,
    offset: usize,
    stmt: &str,
    inserted: &Bytes,
    issue: &Bytes,
    obstruction: &Bytes,
    code: &str,
    mut other: Vec<&Bytes>,
) {
    assert!(!other.is_empty());
    other.sort_by_key(|at| at.start);
    let mut supply = String::from("__rv_place");
    while source.text.contains(&supply) {
        supply.push('_');
    }
    let mut base = source.text.to_owned();
    let mut changes = Vec::new();
    let mut previous = obstruction.start;
    for at in other.into_iter().rev() {
        assert!(at.end <= previous && (at.end <= issue.start || issue.end <= at.start));
        let owner = &source.text[at.clone()];
        assert_eq!(owner, &source.text[issue.clone()]);
        let place = format!(
            "(*{{ fn {supply}<T: ?Sized>(_: &T) -> &'static T {{ loop {{}} }} {supply}(&{owner}) }})"
        );
        base.replace_range(at.clone(), &place);
        changes.push((at.end, place.len() - at.len()));
        previous = at.start;
    }
    let shifted = |site: &Bytes| {
        let delta: usize = changes
            .iter()
            .filter(|(end, _)| *end <= site.start)
            .map(|(_, n)| n)
            .sum();
        site.start + delta..site.end + delta
    };
    assert!(issue.end <= obstruction.start && obstruction.end <= offset);
    assert!(diagnostics(&base).unwrap().is_empty());
    base.insert_str(offset + base.len() - source.text.len(), stmt);
    let errors = diagnostics(&base).unwrap();
    assert!(
        errors.iter().any(|error| {
            if error["code"]["code"] != code {
                return false;
            }
            let spans = error["spans"].as_array().unwrap();
            spans
                .iter()
                .any(|s| s["is_primary"] == true && covers(s, &shifted(obstruction)))
                && spans
                    .iter()
                    .any(|s| s["is_primary"] == false && covers(s, &shifted(issue)))
                && spans.iter().any(|s| {
                    s["is_primary"] == false
                        && covers(s, &shifted(inserted))
                        && s["label"]
                            .as_str()
                            .is_some_and(|l| l.contains("later used"))
                })
        }),
        "missing separate conflict for {issue:?} and {obstruction:?}: {errors:?}"
    );
}

impl Question<'_> {
    fn without_moves(&self, source: &Source<'_>, offset: usize, stmt: &str, added: &Bytes) {
        // Keep the name lookup and the type required at each moved
        // operand. The replacement supplies a fresh value of that
        // type while only reading the binding. Compile, never run.
        let mut code = source.text.to_owned();
        let mut supply = String::from("__rv_supply");
        while code.contains(&supply) {
            supply.push('_');
        }
        let mut previous = offset;
        for site in self.spent.iter().rev() {
            assert!(site.end <= previous);
            let operand = &source.text[site.clone()];
            let fresh =
                format!("{{ fn {supply}<T>(_: &T) -> T {{ loop {{}} }} {supply}(&{operand}) }}");
            code.replace_range(site.clone(), &fresh);
            previous = site.start;
        }
        assert!(diagnostics(&code).unwrap().is_empty());
        let displacement = code.len() - source.text.len();
        let at = added.start + displacement..added.end + displacement;
        code.insert_str(offset + displacement, stmt);
        let errors = diagnostics(&code).unwrap();
        assert!(errors.iter().all(|e| e["code"]["code"] != "E0382"));
        assert!(
            errors.iter().any(|e| e["code"]["code"] == "E0381"
                && e["spans"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s["is_primary"] == true && covers(s, &at))),
            "{errors:?}"
        );
    }

    pub(in super::super) fn check(&self, source: &Source<'_>, row: usize, op: &str) {
        let name = self.spelling;
        // A leading separator finishes a unit tail. A discarded
        // reference expression exercises a real use by value.
        let stmt = format!("; {op}{name};\n");
        let pointed = op.ends_with('*');
        let mutable = op.ends_with("&mut ") || op.ends_with("&mut *");
        let allowed = match (pointed, mutable) {
            (true, true) => self.through.expect("write through a pointer"),
            (false, true) => self.exclusive,
            (_, false) => self.read,
        };
        let mut edit = source.text.to_owned();
        let offset = source.physical[row];
        edit.insert_str(offset, &stmt);
        let mut errors = diagnostics(&edit).unwrap();
        let mut annotation = None;
        if errors.len() == 1 && errors[0]["code"]["code"] == "E0282" {
            // Dereferencing a slot before rustc reaches its first
            // assignment can require its type earlier. State exactly
            // the type on its heading and still demand E0381.
            let (at, ty) = self
                .annotation
                .as_ref()
                .expect("unexpected inference error");
            assert!(!allowed && pointed && at.end <= offset);
            assert!(errors[0]["spans"]
                .as_array()
                .unwrap()
                .iter()
                .any(|span| covers(span, at)));
            let stated = format!(": {ty}");
            let mut typed = source.text.to_owned();
            typed.insert_str(at.end, &stated);
            assert!(diagnostics(&typed).unwrap().is_empty());
            edit.insert_str(at.end, &stated);
            annotation = Some((at.end, stated.len()));
            errors = diagnostics(&edit).unwrap();
            assert!(
                errors.iter().any(|e| e["code"]["code"] == "E0381"),
                "{row} {stmt} {errors:?}"
            );
        }
        // A witness can be after the insertion, even in a different arm.
        let shift = |i| i + annotation.filter(|&(k, _)| k <= i).map_or(0, |(_, n)| n);
        let start = shift(offset) + 2 + op.len();
        let inserted = start..start + name.len();
        let translated = |site: &Bytes| {
            let add =
                shift(site.start) - site.start + if site.start >= offset { stmt.len() } else { 0 };
            site.start + add..site.end + add
        };
        let context = || {
            let diagnoses = errors
                .iter()
                .map(|e| {
                    let spans = e["spans"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| {
                            format!(
                                "{}{}..{} {}",
                                if s["is_primary"] == true { "*" } else { "" },
                                s["byte_start"],
                                s["byte_end"],
                                s["label"]
                            )
                        })
                        .collect::<Vec<_>>();
                    format!("{} {spans:?}", e["code"]["code"])
                })
                .collect::<Vec<_>>();
            format!("after row {row}, {stmt}expected allowed={allowed}, got {diagnoses:?}")
        };
        assert_eq!(errors.is_empty(), allowed, "{}", context());
        let mut expired = BTreeSet::new();
        let mut reasons = BTreeSet::new();
        let mut competing = BTreeMap::new();
        let mut spent = false;
        let mut empty = false;
        let mut loan = false;
        let mut moved = BTreeSet::new();
        let mut collision = false;
        for err in &errors {
            let code = err["code"]["code"].as_str().unwrap_or("");
            let spans = err["spans"].as_array().unwrap();
            let at = |site: &Bytes, primary: bool| {
                spans
                    .iter()
                    .any(|s| s["is_primary"] == primary && covers(s, site))
            };
            let primary = |site: &Bytes| at(&translated(site), true);
            let secondary = |site: &Bytes| at(&translated(site), false);
            let on_edit = at(&inserted, true);
            if (!self.invalid.is_empty() || self.moved_holder)
                && !on_edit
                && matches!(
                    code,
                    "E0505" | "E0506" | "E0597" | "E0502" | "E0499" | "E0503"
                )
            {
                let later = spans.iter().any(|s| {
                    s["is_primary"] == false
                        && covers(s, &inserted)
                        && s["label"]
                            .as_str()
                            .is_some_and(|l| l.contains("later used"))
                });
                let end = code == "E0597";
                let matches_issue =
                    |site: &Bytes| if end { primary(site) } else { secondary(site) };
                let issued = self
                    .path
                    .iter()
                    .find(|site| matches_issue(site))
                    .unwrap_or_else(|| panic!("{}", context()));
                let mut linked = false;
                let mut later_use = false;
                for (anchor, c) in self
                    .invalid
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.codes.contains(code))
                {
                    for (i, (issue, site)) in c.pairs.iter().enumerate() {
                        if matches_issue(issue) && if end { secondary(site) } else { primary(site) }
                        {
                            expired.insert((anchor, i));
                            reasons.insert((anchor, code));
                            linked = true;
                            // An edit can fill a hole and reconnect an
                            // existing use beyond the linked conflict.
                            // The edit may be on either side of it.
                            if self.extension {
                                let after = translated(site).end;
                                later_use |= spans.iter().any(|s| {
                                    s["is_primary"] == false
                                        && s["byte_start"]
                                            .as_u64()
                                            .is_some_and(|i| i as usize >= after)
                                        && s["label"]
                                            .as_str()
                                            .is_some_and(|l| l.contains("later used"))
                                });
                            }
                        } else if matches!(code, "E0502" | "E0506")
                            && primary(site)
                            && c.shared.contains(issue)
                            && c.shared.iter().any(secondary)
                        {
                            competing.insert((anchor, i), code);
                        }
                    }
                }
                assert!(later || later_use, "{}", context());
                if !linked {
                    // A further diagnostic must still name an issue
                    // on this path and a specific intervening action.
                    assert!(
                        spans.iter().any(|s| {
                            let start = s["byte_start"].as_u64().unwrap() as usize;
                            let stop = s["byte_end"].as_u64().unwrap() as usize;
                            s["is_primary"] == !end
                                && translated(issued).end <= start
                                && stop <= shift(offset)
                                && s["label"].as_str().is_some_and(|label| match code {
                                    "E0502" => label.contains("mutable borrow"),
                                    "E0499" => label.contains("second mutable borrow"),
                                    "E0503" => label.contains("use of borrowed"),
                                    "E0505" => label.contains("move out of"),
                                    "E0506" => label.contains("assigned to here"),
                                    _ => label.contains("dropped here"),
                                })
                        }),
                        "{}",
                        context()
                    );
                }
            } else {
                assert!(on_edit, "{}", context());
                if self.self_conflict.as_ref().is_some_and(secondary)
                    && matches!(code, "E0499" | "E0502" | "E0503")
                {
                    assert!(
                        match code {
                            "E0499" => mutable,
                            "E0502" => !mutable,
                            _ => pointed && !op.contains('&'),
                        },
                        "{}",
                        context()
                    );
                    collision = true;
                    continue;
                }
                match code {
                    "E0382" if self.moved_holder && self.spent.is_empty() => spent = true,
                    "E0381" if self.may_be_empty && !self.read => empty = true,
                    "E0382" if !self.spent.is_empty() => {
                        spent |= self.moved_holder;
                        let before = moved.len();
                        for (i, site) in self.spent.iter().enumerate() {
                            if secondary(site) {
                                moved.insert(i);
                            }
                        }
                        assert!(moved.len() > before, "{}", context());
                    }
                    "E0381" | "E0382"
                        if !self.read
                            && self.invalid.is_empty()
                            && self.spent.is_empty()
                            && !self.moved_holder => {}
                    "E0596" if mutable && self.fixed && !pointed => {}
                    "E0499" if mutable && self.active.iter().any(secondary) => loan = true,
                    "E0503"
                        if !self.read
                            && pointed
                            && !op.contains('&')
                            && self.active.iter().any(secondary) =>
                    {
                        loan = true
                    }
                    "E0502" if (mutable || !self.read) && self.active.iter().any(secondary) => {
                        loan = true
                    }
                    _ => panic!("{}", context()),
                }
            }
        }
        assert_eq!(spent, self.moved_holder, "{}", context());
        if self.may_be_empty && !self.spent.is_empty() {
            // On this compiler a reachable move takes priority over
            // missing initialization. Demand the exact move sites on
            // the original edit AND E0381 with just those moves masked.
            assert!(!empty && annotation.is_none(), "{}", context());
            self.without_moves(source, offset, &stmt, &inserted);
        } else {
            assert_eq!(empty, self.may_be_empty, "{}", context());
        }
        assert_eq!(collision, self.self_conflict.is_some(), "{}", context());
        let mut separate = BTreeSet::new();
        for (owner, conflict) in self.invalid.iter().enumerate() {
            for (i, (issue, site)) in conflict.pairs.iter().enumerate() {
                if expired.contains(&(owner, i)) {
                    continue;
                }
                // Before isolating the issue require the same error
                // at this operation on this owner's other shared loan.
                assert!(annotation.is_none(), "{}", context());
                let code = *competing
                    .get(&(owner, i))
                    .unwrap_or_else(|| panic!("{}", context()));
                let others = conflict
                    .shared
                    .iter()
                    .filter(|second| *second != issue && second.end <= site.start)
                    .collect();
                isolated(source, offset, &stmt, &inserted, issue, site, code, others);
                reasons.insert((owner, code));
                assert!(separate.insert((owner, i)));
            }
        }
        expired.extend(separate);
        assert_eq!(
            expired.len(),
            self.invalid.iter().map(|c| c.pairs.len()).sum::<usize>(),
            "{}",
            context()
        );
        let required: BTreeSet<_> = self
            .invalid
            .iter()
            .enumerate()
            .flat_map(|(i, c)| c.codes.iter().map(move |&code| (i, code)))
            .collect();
        assert_eq!(reasons, required, "{}", context());
        if !self.spent.is_empty() {
            assert_eq!(moved.len(), self.spent.len(), "{}", context());
            assert_eq!(loan, mutable && !self.active.is_empty(), "{}", context());
        } else if (mutable && (!self.fixed || pointed) || !self.read) && !self.active.is_empty() {
            assert!(loan, "{}", context());
        }
    }
}
