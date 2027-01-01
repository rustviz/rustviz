//! Check the errors of inserting each advertised use in a fresh
//! copy of the original program. Every first conflict needs both
//! ends of an actual compiler diagnostic.
use super::*;

mod alternatives;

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

    pub(in super::super) fn check(&self, source: &Source<'_>, offset: usize, op: &str) {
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
        let row = source.file_line(offset);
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
            format!("at L{row} byte {offset}, {stmt}expected allowed={allowed}, got {diagnoses:?}")
        };
        assert_eq!(errors.is_empty(), allowed, "{}", context());
        let mut expired = BTreeSet::new();
        let mut reasons = BTreeSet::new();
        let mut spent = false;
        let mut empty = false;
        let mut loan = false;
        let mut moved = BTreeSet::new();
        let mut collision = false;
        let mut additional = BTreeMap::<usize, BTreeSet<usize>>::new();
        for (index, err) in errors.iter().enumerate() {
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
            if (!self.invalid.is_empty() || self.moved_pointer)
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
                let original = self.path.iter().find(|site| matches_issue(site));
                let mut linked = false;
                for (anchor, c) in self
                    .invalid
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.codes.contains(code))
                {
                    for (i, (issue, site)) in c.pairs.iter().enumerate() {
                        if matches_issue(issue) && if end { secondary(site) } else { primary(site) }
                        {
                            assert!(
                                original.is_some() && self.path.contains(issue),
                                "{}",
                                context()
                            );
                            if let Some(line) = c.line {
                                // A later conflict moved down by the line we inserted.
                                let line = (line + usize::from(site.start >= offset)) as u64;
                                assert!(
                                    spans.iter().any(|s| {
                                        s["is_primary"] == !end
                                            && covers(s, &translated(site))
                                            && s["line_start"].as_u64().unwrap() <= line
                                            && line <= s["line_end"].as_u64().unwrap()
                                    }),
                                    "L{line} outside the conflict span: {}",
                                    context()
                                );
                            }
                            expired.insert((anchor, i));
                            reasons.insert((anchor, code));
                            linked = true;
                        }
                    }
                }
                if self.extension && linked {
                    // A newly connected component can have a later
                    // requirement already in the unedited program.
                    assert!(
                        later
                            || spans.iter().any(|s| s["is_primary"] == false
                                && s["label"]
                                    .as_str()
                                    .is_some_and(|l| l.contains("later used"))),
                        "{}",
                        context()
                    );
                } else {
                    assert!(later, "{}", context());
                }
                if !linked {
                    // The edited use can need a lifetime beyond
                    // the actual chain. Such an error must be extra,
                    // uniquely identified and separately reproducible.
                    let issued = if let Some(site) = original {
                        site
                    } else {
                        assert!(!self.extension && annotation.is_none(), "{}", context());
                        let mut found = self
                            .other_inputs
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| matches_issue(s));
                        let (j, issue) = found.next().unwrap_or_else(|| panic!("{}", context()));
                        assert!(
                            found.next().is_none() && issue.end <= offset,
                            "{}",
                            context()
                        );
                        additional.entry(j).or_default().insert(index);
                        issue
                    };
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
                if let Some(site) = self.transfer.as_ref().filter(|_| code == "E0382") {
                    if !secondary(site) {
                        assert!(annotation.is_none());
                        assert!(
                            spans.iter().any(|s| s["is_primary"] == false
                                && s["label"]
                                    .as_str()
                                    .is_some_and(|l| l.ends_with("moved due to this method call"))),
                            "{}",
                            context()
                        );
                        super::super::dates::braced(
                            source, site, offset, &stmt, &inserted, &errors,
                        );
                    }
                }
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
                    "E0382" if self.moved_pointer && self.spent.is_empty() => spent = true,
                    "E0381" if self.may_be_empty && !self.read => empty = true,
                    "E0382" if !self.spent.is_empty() => {
                        spent |= self.moved_pointer;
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
                            && !self.moved_pointer => {}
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
        assert_eq!(spent, self.moved_pointer, "{}", context());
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
        let original = alternatives::Original {
            source: source.text,
            offset,
            stmt: &stmt,
            inserted: &inserted,
            errors: &errors,
        };
        if annotation.is_none() && !self.invalid.is_empty() {
            original.check(self, &mut expired);
        }
        for (i, reported) in additional {
            original.additional(&self.other_inputs[i], &reported);
        }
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
