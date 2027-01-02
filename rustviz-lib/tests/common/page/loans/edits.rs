//! Check the errors of inserting each advertised use in a fresh
//! copy of the original program. Every first conflict needs both
//! ends of an actual compiler diagnostic.
use super::super::dates::scalar_operand;
use super::*;

mod alternatives;
mod demand;

impl Action {
    fn code(self, exclusive: bool) -> Option<&'static str> {
        use Action::*;
        Some(match (self, exclusive) {
            (Move, _) => "E0505",
            (End, _) => "E0597",
            (Update, true) | (Read, true) => "E0503",
            (Update, false) | (Assign, _) => "E0506",
            (Mutable, true) => "E0499",
            (Mutable, false) | (Shared, true) => "E0502",
            (Read | Shared, false) => return None,
        })
    }

    // The primary span of an assignment can include a second
    // conflicting use, as in n += n. Only its left operand can
    // explain the diagnostic covering the whole expression.
    fn write(e: &serde_json::Value, text: &str) -> Option<(Self, Bytes)> {
        if !matches!(e["code"]["code"].as_str(), Some("E0503" | "E0506")) {
            return None;
        }
        use syn::{spanned::Spanned, BinOp::*};
        e["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["is_primary"] == true)
            .find_map(|s| {
                let at = |key: &str| s[key].as_u64().unwrap() as usize;
                let start = at("byte_start");
                let source = &text[start..at("byte_end")];
                let (action, left) = match syn::parse_str::<syn::Expr>(source).ok()? {
                    syn::Expr::Binary(b)
                        if matches!(
                            b.op,
                            AddAssign(_)
                                | SubAssign(_)
                                | MulAssign(_)
                                | DivAssign(_)
                                | RemAssign(_)
                                | BitXorAssign(_)
                                | BitAndAssign(_)
                                | BitOrAssign(_)
                                | ShlAssign(_)
                                | ShrAssign(_)
                        ) =>
                    {
                        (Self::Update, b.left)
                    }
                    syn::Expr::Assign(a) => (Self::Assign, a.left),
                    _ => return None,
                };
                let range = left.span().byte_range();
                Some((action, start + range.start..start + range.end))
            })
    }

    fn target(e: &serde_json::Value, text: &str, site: &Bytes) -> bool {
        let mut primary = e["spans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["is_primary"] == true);
        if primary.clone().any(|s| covers(s, site)) {
            return Self::write(e, text)
                .is_none_or(|(_, left)| left.start <= site.start && site.end <= left.end);
        }
        e["code"]["code"] == "E0503"
            && primary.any(|s| {
                let start = s["byte_start"].as_u64().unwrap() as usize;
                let end = s["byte_end"].as_u64().unwrap() as usize;
                scalar_operand(text, start..end).as_ref() == Some(site)
            })
    }

    // Only the write of an update obstructs a shared loan.
    // If some issue is stopped at the implicit read of the
    // same update, that broader description covers both.
    fn claim(self, c: &Conflict, site: &Bytes) -> Self {
        if self == Self::Update && !c.pairs.iter().any(|p| p.site == *site && p.exclusive) {
            Self::Assign
        } else {
            self
        }
    }

    fn observed(e: &serde_json::Value, text: &str, exclusive: bool) -> Self {
        use Action::*;
        let code = e["code"]["code"].as_str().unwrap();
        let action = match code {
            "E0505" => Move,
            "E0597" => End,
            "E0499" => Mutable,
            "E0502" if exclusive => Shared,
            "E0502" => Mutable,
            "E0503" | "E0506" if matches!(Self::write(e, text), Some((Update, _))) => Update,
            "E0503" => Read,
            "E0506" => Assign,
            _ => panic!("unexpected conflict {code}"),
        };
        assert_eq!(action.code(exclusive), Some(code));
        action
    }
}

impl Question<'_> {
    // Check the same claim, links and completion line whether
    // the compiler named this input first or in an isolation.
    fn check_pair(
        &self,
        source: &Source<'_>,
        edit: &str,
        e: &serde_json::Value,
        owner: usize,
        index: usize,
    ) -> Action {
        let c = &self.invalid[owner];
        let p = &c.pairs[index];
        let action = Action::observed(e, edit, p.exclusive).claim(c, &p.site);
        assert!(self.path.contains(&p.issue));
        assert!(
            c.actions.contains(&action),
            "{action:?} outside {:?}",
            c.actions
        );
        if let Some(line) = c.line {
            // The number dates the completed operation in
            // the original file, independently of the edit.
            assert_eq!(
                line,
                super::super::dates::completion(source, p.site.start),
                "wrong conflict date"
            );
        }
        action
    }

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
            assert!(!allowed && (pointed || name.contains('.')) && at.end <= offset);
            let start = offset + 2 + op.len();
            let use_site = if pointed {
                start - 1..start + name.len()
            } else {
                start..start + name.find('.').unwrap()
            };
            assert!(errors[0]["spans"]
                .as_array()
                .unwrap()
                .iter()
                .any(|span| span["is_primary"] == false
                    && covers(span, &use_site)
                    && span["label"] == "type must be known at this point"));
            assert!(errors[0]["spans"]
                .as_array()
                .unwrap()
                .iter()
                .any(|span| span["is_primary"] == true && covers(span, at)));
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
        let mut partial = false;
        let mut empty = false;
        let mut loan = false;
        let mut moved = BTreeSet::new();
        let mut collision = false;
        let mut additional = BTreeMap::<(usize, usize), BTreeSet<usize>>::new();
        let mut cycle = BTreeSet::new();
        // If the explanation has no first loss, an *additional* error
        // can still cite an actual receipt. Require the same exclusion
        // control as for an issue which only reaches the declaration.
        let otherwise = self.invalid.is_empty()
            && (self.self_conflict.is_some() || self.may_be_empty || self.awaiting)
            && !self.path.is_empty();
        let mut connected = BTreeMap::new();
        // The original obstacle can be earlier than the proposed
        // use even for a conflict outside the actual receipt chain.
        // A sibling arm cannot take a direct demand from this edit.
        let consequence = |site: &Bytes| {
            if site.end <= offset && self.loans.arms.intersect(site.start, self.ways) != 0 {
                demand::Goal::Insertion
            } else {
                demand::Goal::Absent
            }
        };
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
            let issue = |exclusive: bool| {
                self.active
                    .iter()
                    .any(|(site, kind)| *kind == exclusive && secondary(site))
            };
            if (!self.invalid.is_empty()
                || self.moved_pointer
                || !self.demanded.is_empty()
                || otherwise)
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
                let mut linked = None;
                for (anchor, c) in self.invalid.iter().enumerate() {
                    for (i, p) in c.pairs.iter().enumerate() {
                        let (issue, site) = (&p.issue, &p.site);
                        if matches_issue(issue)
                            && if end {
                                secondary(site)
                            } else {
                                Action::target(err, &edit, &translated(site))
                            }
                        {
                            assert!(original.is_some(), "{}", context());
                            let action = self.check_pair(source, &edit, err, anchor, i);
                            expired.insert((anchor, i));
                            reasons.insert((anchor, action));
                            let goal = consequence(site);
                            if let Some(old) = linked.replace(goal) {
                                assert_eq!(old, goal);
                            }
                        }
                    }
                }
                if let Some(goal) = linked {
                    if !later {
                        assert!(annotation.is_none(), "{}", context());
                        if !self.extension {
                            assert_eq!(goal, demand::Goal::Insertion, "{}", context());
                        }
                        connected.insert(index, (original.unwrap(), goal));
                    }
                } else {
                    // The edited use can need a lifetime beyond
                    // the actual chain. Such an error must be extra,
                    // uniquely identified and separately reproducible.
                    let issued = if let Some(site) = original.filter(|_| !otherwise) {
                        site
                    } else {
                        assert!((!self.extension || otherwise) && later, "{}", context());
                        let mut found = self
                            .demanded
                            .iter()
                            .chain(self.path.iter().filter(|_| otherwise))
                            .filter(|s| matches_issue(s));
                        let issue = found.next().unwrap_or_else(|| panic!("{}", context()));
                        assert!(
                            found.next().is_none() && issue.end <= offset,
                            "{}",
                            context()
                        );
                        additional
                            .entry((issue.start, issue.end))
                            .or_default()
                            .insert(index);
                        issue
                    };
                    let mut obstacles = spans.iter().filter(|s| {
                        let start = s["byte_start"].as_u64().unwrap() as usize;
                        let stop = s["byte_end"].as_u64().unwrap() as usize;
                        s["is_primary"] == !end
                            && translated(issued).end <= start
                            && (stop <= shift(offset) || start >= shift(offset) + stmt.len())
                            && s["label"].as_str().is_some_and(|label| match code {
                                "E0502" => label.contains("mutable borrow"),
                                "E0499" => label.contains("second mutable borrow"),
                                "E0503" => label.contains("use of borrowed"),
                                "E0505" => label.contains("move out of"),
                                "E0506" => label.contains("assigned to here"),
                                _ => label.contains("dropped here"),
                            })
                    });
                    let obstacle = obstacles.next().unwrap_or_else(|| panic!("{}", context()));
                    assert!(obstacles.next().is_none(), "{}", context());
                    let stop = obstacle["byte_end"].as_u64().unwrap() as usize;
                    if later {
                        assert!(stop <= shift(offset), "{}", context());
                    } else {
                        // A second effect through an existing demand.
                        // No such effect pays for a missing first pair.
                        assert!(
                            original == Some(issued)
                                && annotation.is_none()
                                && issued.end <= offset,
                            "{}",
                            context()
                        );
                        let start = obstacle["byte_start"].as_u64().unwrap() as usize;
                        let goal = consequence(&(start..stop));
                        connected.insert(index, (issued, goal));
                    }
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
                // The last use and the obstacle can be this
                // same insertion. Otherwise require the exact
                // three spans of a conflict with a later demand.
                let mut blocked = self.cycles.iter().filter(|s| secondary(s));
                if let Some(issuing) = blocked.next() {
                    let at_use = spans.iter().any(|s| {
                        s["is_primary"] == true
                            && covers(s, &inserted)
                            && s["label"]
                                .as_str()
                                .is_some_and(|l| l.contains("later used"))
                    });
                    let (first, second, last) = if mutable {
                        (
                            "first mutable borrow occurs here",
                            "second mutable borrow occurs here",
                            "first borrow later used here",
                        )
                    } else {
                        (
                            "mutable borrow occurs here",
                            "immutable borrow occurs here",
                            "mutable borrow later used here",
                        )
                    };
                    let connected_use = self.active.is_empty()
                        && spans.len() == 3
                        && issuing.end <= offset
                        && self.demanded.contains(issuing)
                        && spans.iter().any(|s| {
                            s["is_primary"] == false
                                && covers(s, &translated(issuing))
                                && s["label"] == first
                        })
                        && spans.iter().any(|s| {
                            s["is_primary"] == true && covers(s, &inserted) && s["label"] == second
                        })
                        && spans.iter().any(|s| {
                            s["is_primary"] == false
                                && s["label"] == last
                                && s["byte_start"].as_u64().unwrap() as usize
                                    >= shift(offset) + stmt.len()
                        });
                    if at_use || connected_use {
                        assert!(!self.read && annotation.is_none() && !self.invalid.is_empty());
                        assert!(blocked.next().is_none());
                        assert_eq!(code, if mutable { "E0499" } else { "E0502" });
                        assert!(cycle.insert(index));
                        if connected_use {
                            // Require two independent controls. This
                            // report must vanish both when separating
                            // the reborrow and when separating the use.
                            connected.insert(index, (issuing, demand::Goal::Cycle));
                        }
                        continue;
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
                    "E0382" if !self.missing.is_empty() => {
                        assert!(self.missing.iter().any(secondary), "{}", context());
                        partial = true;
                    }
                    "E0382" if self.moved_pointer && self.spent.is_empty() => spent = true,
                    "E0381" if (self.awaiting || self.may_be_empty) && !self.read => empty = true,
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
                    "E0499" if mutable && issue(true) => loan = true,
                    "E0503" if pointed && !op.contains('&') && issue(true) => loan = true,
                    "E0502" if issue(!mutable) => loan = true,
                    _ => panic!("{}", context()),
                }
            }
        }
        assert_eq!(spent, self.moved_pointer, "{}", context());
        assert_eq!(partial, !self.missing.is_empty(), "{}", context());
        if self.may_be_empty && !self.spent.is_empty() {
            // On this compiler a reachable move takes priority over
            // missing initialization. Demand the exact move sites on
            // the original edit AND E0381 with just those moves masked.
            assert!(!empty && annotation.is_none(), "{}", context());
            self.without_moves(source, offset, &stmt, &inserted);
        } else {
            assert_eq!(empty, self.awaiting || self.may_be_empty, "{}", context());
        }
        assert_eq!(collision, self.self_conflict.is_some(), "{}", context());
        let typed;
        let base = if annotation.is_some() {
            // Keep the annotation through the exclusion controls.
            typed = format!(
                "{}{}",
                &edit[..shift(offset)],
                &edit[shift(offset) + stmt.len()..]
            );
            typed.as_str()
        } else {
            source.text
        };
        let original = alternatives::Original {
            source: base,
            edited: &edit,
            offset: shift(offset),
            stmt: &stmt,
            inserted: &inserted,
            errors: &errors,
        };
        for ((start, end), reported) in additional {
            if annotation.is_none() && !otherwise {
                if let Some((owner, pair, action)) =
                    original.earlier_shared(source, self, &(start..end), &reported)
                {
                    assert!(expired.insert((owner, pair)));
                    reasons.insert((owner, action));
                    continue;
                }
            }
            // A later access can itself be a supplier. Only an
            // alternative loan on the same place, recoverable from
            // this edit's predecessors, can take over its effect.
            let mut competitors = Vec::new();
            if reported.len() > 1 {
                for places in self.loans.issues.values() {
                    if places.iter().all(|t| source.issue_span(*t) != (start..end)) {
                        continue;
                    }
                    for t in places {
                        let s = source.issue_span(*t);
                        if self.loans.exclusive.contains(t)
                            && s.start >= end
                            && s.end <= offset
                            && (self.demanded.contains(&s) || (otherwise && self.path.contains(&s)))
                            && self.loans.arms.intersect(s.start, self.ways) != 0
                        {
                            let shifted = shift(s.start)..shift(s.end);
                            if !competitors.contains(&shifted) {
                                competitors.push(shifted);
                            }
                        }
                    }
                }
            }
            original.additional(&[&(shift(start)..shift(end))], &reported, &competitors);
        }
        if !cycle.is_empty() {
            // Suppress all the competing issuing sites. Removing
            // just the first may make another take its place.
            let masked: Vec<_> = self.cycles.iter().filter(|s| s.end <= offset).collect();
            original.additional(&masked, &cycle, &[]);
        }
        let control;
        let original = if connected.is_empty() {
            original
        } else {
            control = demand::separate(source, self, &original, &connected);
            alternatives::Original {
                source: &control.source,
                edited: &control.edited,
                errors: &control.errors,
                offset: control.offset,
                inserted: &control.inserted,
                ..original
            }
        };
        if annotation.is_none() && !self.invalid.is_empty() {
            original.check(self, &mut expired, &mut reasons);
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
            .flat_map(|(i, c)| c.actions.iter().map(move |&action| (i, action)))
            .collect();
        assert_eq!(reasons, required, "{}", context());
        if !self.spent.is_empty() {
            assert_eq!(moved.len(), self.spent.len(), "{}", context());
        }
        // At an edit before activation, only a mutable loan that
        // has already begun can object to a read. Any current loan
        // can object to a new mutable borrow, even on a fixed slot.
        // This is independent of E0381, E0382 and E0596.
        let conflicts = if mutable {
            !self.active.is_empty()
        } else {
            self.active_mut
        };
        assert_eq!(loan, conflicts, "{}", context());
    }
}

#[test]
fn a_pattern_diagnostic_only_witnesses_its_own_scalar_operand() {
    let text = "#!/usr/bin/env rust\nfn f() { if let true = (α) {} if let true = *p {} if let 4 = g(α) {} if let None = a {} }";
    let site = |s: &str| {
        let i = text.find(s).unwrap();
        i..i + s.len()
    };
    let diagnostic = |code: &str, r: Bytes| {
        serde_json::json!({
            "code": {"code": code},
            "spans": [{"byte_start": r.start, "byte_end": r.end, "is_primary": true}]
        })
    };
    let first = diagnostic("E0503", site("true"));
    assert!(Action::target(&first, text, &site("α")));
    let second = text.rfind("true").unwrap();
    let p = site("p {}").start;
    assert!(!Action::target(&first, text, &(p..p + 1)));
    assert!(Action::target(
        &diagnostic("E0503", second..second + 4),
        text,
        &(p..p + 1)
    ));
    assert!(!Action::target(
        &diagnostic("E0506", site("true")),
        text,
        &site("α")
    ));
    assert!(!Action::target(
        &diagnostic("E0503", site("tru")),
        text,
        &site("α")
    ));
    assert_eq!(scalar_operand(text, site("4")), None);
    assert_eq!(scalar_operand(text, site("None")), None);
}
