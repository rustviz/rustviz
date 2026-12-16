//! Score *events*, not wording. Match a contract obligation to a printed
//! occurrence once, by body, slot and MIR cut. No credit for a related
//! clause on the same row. This module never authorizes a sentence.
use super::*;

fn matches_effect(c: &Value, p: &verify::Proven, issues: &BTreeMap<(u32, u64), String>) -> bool {
    let e = &c["effect"];
    let d = p.domain();
    let Some((b, _)) = c["stmt"].as_str().and_then(|s| s.split_once('#')) else {
        return false;
    };
    if b.parse().ok() != Some(d.body.def_index()) {
        return false;
    }
    if let Fact::Parameter { dest, part: None } = p.fact() {
        return c["argument"] == json!(dest.id);
    }
    let xy = |l: Location| json!([l.block.as_u32(), l.statement_index]);
    let at = match d.witness {
        MarkWitness::Point(c) => c.at(),
        MarkWitness::Edge(a, _) => a,
        _ => return false,
    };
    let occ = &e["occurrence"];
    if occ["at"] != xy(at) {
        return false;
    }
    if let Fact::Drop { exit, .. } = p.fact() {
        if occ["exit"] != json!(exit) {
            return false;
        }
    } else if !occ["exit"].is_null() {
        return false;
    }
    if c["rule"] == "CENSUS.RESULT" {
        return matches!(p.fact(), Fact::Result { .. })
            && matches!(d.witness,MarkWitness::Edge(_,to) if xy(to)==occ["successor"]);
    }
    let slot = &e["slot"];
    match (e["role"].as_str(), p.fact()) {
        (
            Some("Init"),
            Fact::Parameter {
                dest,
                part: Some(_),
            },
        ) => slot["Place"] == json!(dest.id),
        (
            Some("Move"),
            Fact::Move {
                source, operand, ..
            },
        )
        | (
            Some("Copy"),
            Fact::Copy {
                source, operand, ..
            },
        ) => slot["Place"] == json!(source.id) || slot["Operand"] == json!(operand),
        (Some("Borrow"), Fact::Reserve { loan } | Fact::Borrow { loan, .. })
        | (Some("BorrowEnd"), Fact::End { loan, .. }) => {
            if matches!(p.fact(), Fact::End { .. })
                && !matches!(d.witness,MarkWitness::Edge(_,z) if xy(z)==occ["successor"])
            {
                return false;
            }
            let Some(k) = slot["Loan"]["loan"].as_u64() else {
                return false;
            };
            slot["Loan"]["origin"] == "borrowck"
                && match loan.index {
                    Some(i) => k == i as u64,
                    None => issues.get(&(d.body.def_index(), k)) == Some(&loan.issue),
                }
        }
        (
            Some("Drop"),
            Fact::Drop {
                place,
                temporary: false,
                ..
            },
        )
        | (
            Some("TempDrop"),
            Fact::Drop {
                place,
                temporary: true,
                ..
            },
        ) => slot["Place"] == json!(place.id),
        _ => false,
    }
}

// The older transport census overlaps the event census. Score it
// separately, conservatively: an actual delivery must name *both*
// endpoints and the precise read or producing call, including staging.
// Do not give credit for a source-only fact or a generic store.
fn delivered(t: &crate::facts::draw_model::transfers::Transfer, p: &verify::Proven) -> bool {
    use rustc_middle::mir::RETURN_PLACE;
    let pr = &t.proof;
    if t.alternative
        || !pr.destination_component.is_empty()
        || p.delivery().is_none()
        || p.delivery() != pr.final_at
    {
        return false;
    }
    let at = match p.domain().witness {
        MarkWitness::Point(Cut::At(x)) | MarkWitness::Edge(x, _) => x,
        _ => return false,
    };
    let dest = |to: &Destination| match to {
        Destination::Place(d) => pr.store.as_ref() == Some(&d.id),
        Destination::Return => pr.store == Some(PlaceId::local(RETURN_PLACE)),
        Destination::Call { argument, .. } => pr.argument == Some(argument - 1),
        _ => false,
    };
    match p.fact() {
        Fact::Result { dest, .. } => {
            pr.producer == Some(at) && pr.store.as_ref() == Some(&dest.id) && t.how == "receipt"
        }
        Fact::Move {
            source,
            to,
            operand,
        }
        | Fact::Copy {
            source,
            to,
            operand,
        } => {
            let mode = if matches!(p.fact(), Fact::Move { .. }) {
                "move"
            } else {
                "copy"
            };
            pr.source.as_ref() == Some(&source.id)
                && pr.read == Some(at)
                && pr.operand.is_none_or(|i| i == *operand)
                && dest(to)
                && (t.how == mode || (t.how == "return" && *to == Destination::Return))
        }
        Fact::Borrow { loan, to, .. } => {
            let mode = match loan.kind {
                LoanKind::Shared => "shared",
                LoanKind::Mutable => "mut",
            };
            t.how == mode
                && pr.read == Some(at)
                && pr.source.as_ref() == Some(&loan.source.id)
                && match to {
                    Some(target) => dest(target),
                    None => loan
                        .receiver
                        .as_ref()
                        .is_some_and(|d| pr.store.as_ref() == Some(&d.id)),
                }
        }
        _ => false,
    }
}

pub(super) fn required(log: &svg::Audit, contract: &Value, bodies: &[SingleBody]) -> Value {
    let Some(rows) = contract["census"].as_array() else {
        return Value::Null;
    };
    let mut issues = BTreeMap::new();
    for c in rows {
        if c["effect"]["role"] != "Borrow" {
            continue;
        }
        let Some((b, _)) = c["stmt"].as_str().and_then(|s| s.split_once('#')) else {
            continue;
        };
        let Some(k) = c["effect"]["slot"]["Loan"]["loan"].as_u64() else {
            continue;
        };
        let at = &c["effect"]["occurrence"]["at"];
        if let Ok(b) = b.parse() {
            issues.insert((b, k), format!("bb{}[{}]", at[0], at[1]));
        }
    }
    let mut used = BTreeSet::new();
    let mut out = vec![];
    let mut index = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in log.printed.iter().enumerate() {
        let d = p.domain();
        let at = match d.witness {
            MarkWitness::Point(c) => c.at(),
            MarkWitness::Edge(a, _) => a,
            _ => continue,
        };
        index
            .entry((at.block.as_u32() as u64, at.statement_index as u64))
            .or_default()
            .push(i);
    }
    for c in rows {
        match c["rule"].as_str() {
            Some("CENSUS.TRANSFER" | "CENSUS.RESULT") => {}
            Some("CENSUS.DROP") if !c["required"].is_null() => {}
            _ => continue,
        }
        let at = &c["effect"]["occurrence"]["at"];
        let key = if c["argument"].is_null() {
            at[0].as_u64().zip(at[1].as_u64())
        } else {
            Some((0, 0))
        };
        let id = key
            .and_then(|k| index.get(&k))
            .into_iter()
            .flatten()
            .copied()
            .find(|&i| !used.contains(&i) && matches_effect(c, &log.printed[i], &issues));
        if let Some(i) = id {
            used.insert(i);
        }
        out.push(json!({"rule":c["rule"],"stmt":c["stmt"],"role":if c["rule"]=="CENSUS.RESULT"{json!("Result")}else if c["argument"].is_null(){c["effect"]["role"].clone()}else{json!("Parameter")},
            "source_only":id.is_some_and(|i|matches!(log.printed[i].fact(),Fact::Move{to:Destination::Unspecified,..}|Fact::Copy{to:Destination::Unspecified,..})),
            "roles":c["roles"],"disposition":c["disposition"],"proof":id}));
    }
    used.clear();
    let ids: BTreeMap<_, _> = bodies
        .iter()
        .map(|b| (b.function.body.index.as_u32(), b))
        .collect();
    for row in rows.iter().filter(|r| r["rule"] == "CENSUS.STORE") {
        let stmt = &row["stmts"][0];
        let t = stmt.as_str().and_then(|token| {
            let (b, i) = token.split_once("#transport:")?;
            let b = b.parse::<u32>().ok()?;
            Some((
                b,
                ids.get(&b)?.model.transfers.get(i.parse::<usize>().ok()?)?,
            ))
        });
        let proof = t.and_then(|(body, t)| {
            let at = t.proof.read.or(t.proof.producer)?;
            let key = (at.block.as_u32() as u64, at.statement_index as u64);
            index.get(&key)?.iter().copied().find(|&i| {
                let p = &log.printed[i];
                !used.contains(&i) && p.domain().body.def_index() == body && delivered(t, p)
            })
        });
        if let Some(id) = proof {
            used.insert(id);
        }
        out.push(
            json!({"rule":"CENSUS.STORE","role":"Transport","stmt":stmt,"mode":t.map(|(_,v)|v.how),
            "proof":proof,"disposition":row["disposition"]}),
        );
    }
    Value::Array(out)
}

// Overlapping program cohorts for reporting only. These are compiler
// constructs, never guards for the assertions themselves.
pub(super) fn cohorts(tcx: TyCtxt<'_>, facts: &CrateFacts) -> BTreeSet<&'static str> {
    use rustc_hir::{
        intravisit::{self, Visitor},
        Expr, ExprKind, LetStmt, MatchSource,
    };
    use rustc_middle::{mir::TerminatorKind, ty};
    #[derive(Default)]
    struct Tags(BTreeSet<&'static str>);
    impl<'v> Visitor<'v> for Tags {
        fn visit_expr(&mut self, e: &'v Expr<'v>) {
            match e.kind {
                ExprKind::Closure(..) => {
                    self.0.insert("closures");
                }
                ExprKind::Match(_, _, MatchSource::ForLoopDesugar) => {
                    self.0.insert("for or iterator");
                }
                ExprKind::Match(_, _, MatchSource::TryDesugar(..)) => {
                    self.0.insert("? or let else");
                }
                ExprKind::Match(_, _, MatchSource::FormatArgs) => {
                    self.0.insert("formatting");
                }
                _ => {}
            }
            intravisit::walk_expr(self, e);
        }
        fn visit_local(&mut self, l: &'v LetStmt<'v>) {
            if l.els.is_some() {
                self.0.insert("? or let else");
            }
            intravisit::walk_local(self, l);
        }
    }
    let mut tags = Tags::default();
    for f in &facts.bodies {
        let id = f.def_id.expect_local();
        tags.visit_expr(tcx.hir_body_owned_by(id).value);
        if !f.iterators.is_empty() {
            tags.0.insert("for or iterator");
        }
        if f.loans.iter().any(|l| l.two_phase) {
            tags.0.insert("two-phase");
        }
        let body = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        for ev in f.rows.iter().flat_map(|r| &r.facts) {
            if matches!(ev.fact, crate::facts::Fact::Move { .. })
                && ev.place.as_ref().is_some_and(|p| !p.projection.is_empty())
            {
                let bb = ev.occurrence.at.block;
                let mut work = vec![bb];
                let mut seen = BTreeSet::new();
                while let Some(b) = work.pop() {
                    if !seen.insert(b) {
                        continue;
                    }
                    for next in body[b]
                        .terminator()
                        .successors()
                        .filter(|&n| !body[n].is_cleanup)
                    {
                        if next == bb {
                            tags.0.insert("projected move in loop");
                        }
                        work.push(next);
                    }
                }
            }
        }
        for block in body.basic_blocks.iter() {
            let TerminatorKind::Call { func, .. } = &block.terminator().kind else {
                continue;
            };
            let span = block.terminator().source_info.span;
            if span
                .macro_backtrace()
                .filter_map(|e| e.macro_def_id)
                .any(|id| {
                    [
                        "print_macro",
                        "println_macro",
                        "eprint_macro",
                        "eprintln_macro",
                        "format_macro",
                    ]
                    .iter()
                    .any(|n| tcx.is_diagnostic_item(rustc_span::Symbol::intern(n), id))
                })
            {
                tags.0.insert("formatting");
            }
            if span.from_expansion() {
                continue;
            }
            let Some((callee, _)) = func.const_fn_def() else {
                continue;
            };
            if callee.is_local() {
                continue;
            }
            let sig = tcx
                .fn_sig(callee)
                .instantiate_identity()
                .skip_norm_wip()
                .skip_binder();
            for arg in sig.inputs() {
                if let ty::Ref(region, ..) = arg.kind() {
                    if !region.is_static()
                        && !region.is_erased()
                        && sig.output().walk().any(|a| a.as_region() == Some(*region))
                    {
                        tags.0.insert("library lifetime ties");
                    }
                }
            }
        }
    }
    if tags.0.is_empty() {
        tags.0.insert("other");
    }
    tags.0
}
