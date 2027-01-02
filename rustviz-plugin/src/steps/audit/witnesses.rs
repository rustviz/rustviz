//! Check the claims about references against the compiler witnesses
//! retained before the drawing. Read each operand by position, even
//! when several actuals have the very same origin.
mod dates;
mod holders;
mod probes;
pub(super) use holders::Continuations;

use super::*;
use crate::steps::{
    history::{Action::*, BorrowKind, Cause, History, Input, Mode, Origin, Waiting},
    replay::Proof,
};

// Outlives edges are instantiated at this one application. Start with
// the destination itself and repeatedly close under the declarations.
pub(super) fn sources(bounds: &[[usize; 2]], destination: usize) -> BTreeSet<usize> {
    let mut set = BTreeSet::from([destination]);
    loop {
        let n = set.len();
        for &[longer, shorter] in bounds {
            if set.contains(&shorter) {
                set.insert(longer);
            }
        }
        if n == set.len() {
            return set;
        }
    }
}

fn results(file: &File, proof: &Proof) -> Result<()> {
    let h = &proof.observed;
    ensure!(
        proof
            .loans
            .conversions()
            .eq(h.shared.slices.iter().copied()),
        "wrong implicit conversions"
    );
    let mut calls = BTreeSet::new();
    let mut inputs = proof.loans.formals.iter().peekable();
    for a in &proof.loans.instances {
        let event = h.events.get(a.call).context("missing applied function")?;
        let Call {
            result,
            path,
            slice_of,
            requires,
            args,
            ..
        } = &event.action
        else {
            bail!("application without a call")
        };
        if matches!(result, Kind::Mutable(_)) {
            ensure!(
                a.result.is_some()
                    && a.definition.is_local()
                    && !requires.is_empty()
                    && slice_of.is_none(),
                "mutable result without its signature"
            );
        }
        ensure!(
            a.result.is_some() == result.is_reference(),
            "missing result or wrong signature"
        );
        let mut expected = requires.iter();
        let needed = a.result.map(|r| {
            // A formal forced to be static cannot require a local loan.
            let mut set = sources(&a.outlives, r);
            for permanent in sources(&a.outlives, 0) {
                set.remove(&permanent);
            }
            set
        });
        while let Some(input) = inputs.next_if(|v| v.call == a.call) {
            if result.is_mutable_reference() {
                ensure!(
                    Some(input.region) == a.result,
                    "different mutable input lifetime"
                );
            }
            if needed.as_ref().is_some_and(|s| s.contains(&input.region)) {
                let link = expected.next().context("missing required argument")?;
                ensure!(
                    link.position == input.argument && file.exact(link.site, input.span),
                    "wrong required argument or extent"
                );
            }
        }
        ensure!(expected.next().is_none(), "extra required argument");
        if needed.is_some() {
            ensure!(calls.insert(a.call), "repeated result");
            // The callee's definition on the terminator, independently
            // of its display name or an inferred origin.
            let standard = !a.definition.is_local() && Some(a.definition) == proof.string_view;
            let index = Some(a.definition) == proof.index;
            let written = file.snippet(*path);
            ensure!(
                index == (written.starts_with('[') && written.ends_with(']')),
                "wrong subscript"
            );
            if index {
                ensure!(
                    a.result.is_some()
                        && matches!(result, Kind::Shared(_))
                        && requires.len() == 1
                        && requires[0].position == 0,
                    "wrong Index signature"
                );
            }
            ensure!(
                a.definition.is_local()
                    || index
                    || standard
                    || Some(a.definition) == proof.str_trim,
                "unexpected reference operation"
            );
            let supplier = if standard {
                let [Input::From(k)] = args[..] else {
                    bail!("string argument")
                };
                let (Read { source, .. } | Borrow { source, .. }) = &h.events[k].action else {
                    bail!("missing String receiver")
                };
                Some(source.slot)
            } else {
                None
            };
            ensure!(*slice_of == supplier, "wrong String guarantee");
        }
    }
    ensure!(inputs.next().is_none(), "unmatched formal");
    for (k, e) in h.events.iter().enumerate() {
        if let Call {
            result,
            requires,
            slice_of,
            ..
        } = &e.action
        {
            ensure!(
                calls.contains(&k) == result.is_reference(),
                "result without signature"
            );
            if !result.is_reference() {
                ensure!(
                    requires.is_empty() && slice_of.is_none(),
                    "claim on a ground result"
                );
            }
        }
    }
    Ok(())
}

// Build the complete list for each saved operand. The formatting
// address also guards any loans required by the value it prints.
fn arguments(h: &History) -> Result<()> {
    let shared = &h.shared;
    let mut saved = BTreeMap::new();
    for (call, e) in h.events.iter().enumerate() {
        let Call { args, format, .. } = &e.action else {
            continue;
        };
        for input in args {
            let Input::From(k) = *input.address(&h.events) else {
                continue;
            };
            let mut issues = Vec::new();
            let origin = match h.events[k].action {
                Borrow {
                    receipt, access, ..
                } => {
                    issues.push(k);
                    // Printing a reference holds its value too. When
                    // formatting through it the parent comes instead
                    // from the loan chain of the projected address.
                    if format.is_some() && !access.through {
                        shared.references.get(&receipt).map(|v| v.origin)
                    } else {
                        None
                    }
                }
                Read { receipt, .. } => shared.references.get(&receipt).map(|v| v.origin),
                Call { ref result, .. } if result.is_reference() => Some(Origin::Result(k)),
                _ => None,
            };
            if let Some(value) = origin {
                issues.extend(self::issues(h, &value)?);
            }
            if !issues.is_empty() {
                ensure!(
                    saved.insert(k, Waiting { call, issues }).is_none(),
                    "reused operand"
                );
            }
        }
    }
    ensure!(saved == shared.arguments, "incomplete saved arguments");
    Ok(())
}

// Read a receipt without using the lookup shared by the two walks.
pub(super) fn issues<'a>(h: &'a History, origin: &'a Origin) -> Result<&'a [Id]> {
    Ok(match origin {
        Origin::Issue(id) => std::slice::from_ref(id),
        Origin::Literal | Origin::Parameter(_) => &[],
        Origin::Result(call) => h
            .shared
            .results
            .get(call)
            .context("missing result issues")?,
    })
}

// Reborrows are grouped by destination in the region evidence.
// Match them to events by instruction, including a read through
// a shared pointer that has no corresponding loan. Format operands
// use a separate sequence of private pointers checked by the format
// reader. Conflicts and their first visible date are reconstructed
// for every overlapping place in contract::basis::conflicts.
fn projected_addresses(file: &File, f: &Function, proof: &Proof) -> Result<()> {
    use rustc_lexer::{FrontmatterAllowed, TokenKind as K};
    let dates = &proof.loans.instructions;
    let mut actual = BTreeMap::new();
    for (at, local, field, span) in proof.loans.fields() {
        ensure!(
            actual.insert(at, (local, field, span)).is_none(),
            "repeated projected field"
        );
    }
    let events = &proof.observed.events;
    let mut printing = BTreeSet::new();
    for e in events {
        if let Call {
            format: Some(_),
            args,
            ..
        } = &e.action
        {
            printing.extend(args.iter().filter_map(|v| match v {
                Input::From(k) => Some(*k),
                _ => None,
            }));
        }
    }
    for (i, e) in events.iter().enumerate() {
        let (source, field, shared) = match &e.action {
            Read {
                source,
                mode: Mode::Share,
                field: Some(field),
                ..
            } => (source, field, true),
            Borrow {
                source,
                access,
                field: Some(field),
                ..
            } if access.through => (source, field, false),
            _ => continue,
        };
        if printing.contains(&i) {
            continue;
        }
        let location = holders::location(dates, i)?;
        let (local, index, span) = actual
            .remove(&location)
            .context("missing field instruction")?;
        let binding = f.bindings.get(source.slot).context("missing pointer")?;
        ensure!(
            dates.named.get(&source.slot) == Some(&local)
                && index == field.index
                && binding
                    .members
                    .get(index)
                    .is_some_and(|m| m.path == field.path)
                && matches!(
                    (&binding.ty, shared),
                    (Kind::Shared(_), true) | (Kind::Mutable(_), false)
                ),
            "wrong projected field"
        );
        let outer = file.site(span).context("missing address span")?;
        if source.receiver.is_some() {
            let Some(Write {
                target,
                input: Input::From(id),
                ..
            }) = events.get(i + 1).map(|e| &e.action)
            else {
                bail!("projected pattern without a receiver")
            };
            ensure!(
                *id == i
                    && target.token == field.token
                    && outer.start <= field.token.start
                    && outer.end == field.token.end
                    && e.row == source.date().first,
                "wrong projected pattern instruction"
            );
            continue;
        }
        let mut pos = outer.start;
        let mut tokens = vec![];
        for t in crate::steps::file::selector_tokens(file.snippet(outer), FrontmatterAllowed::No) {
            let start = pos;
            pos += t.len as usize;
            if !matches!(
                t.kind,
                K::Whitespace
                    | K::BlockComment { .. }
                    | K::LineComment { .. }
                    | K::OpenParen
                    | K::CloseParen
            ) {
                tokens.push((
                    t.kind,
                    file.range(start, pos).context("missing field token")?,
                ));
            }
        }
        let mut parts = tokens.as_slice();
        if let [(K::And, _), tail @ ..] = parts {
            parts = match tail {
                [(K::Ident, name), rest @ ..] if file.snippet(*name) == "mut" => rest,
                _ => tail,
            };
        } else {
            ensure!(
                !events
                    .iter()
                    .any(|e| matches!(e.action, Return{input:Input::From(k)} if k==i)),
                "missing returned address"
            );
        }
        if let [(K::Star, _), tail @ ..] = parts {
            parts = tail;
        }
        let [(K::Ident | K::RawIdent, base), names @ ..] = parts else {
            bail!("missing field base")
        };
        let mut spellings = vec![];
        let mut suffix = names.chunks_exact(2);
        let mut expected = field.tokens();
        for pair in &mut suffix {
            let [(K::Dot, _), (K::Ident | K::RawIdent, at)] = pair else {
                bail!("missing field tokens")
            };
            ensure!(expected.next() == Some(*at), "wrong field tokens");
            spellings.push(file.snippet(*at));
        }
        ensure!(
            *base == source.token
                && suffix.remainder().is_empty()
                && expected.next().is_none()
                && spellings.join(".") == field.spelling
                && rustc_parse::lexer::nfc_normalize(file.snippet(*base).trim_start_matches("r#"))
                    .as_str()
                    == binding.name,
            "wrong field tokens"
        );
        ensure!(e.row == base.first, "wrong field date");
    }
    ensure!(actual.is_empty(), "unexplained field instruction");
    Ok(())
}

// An unnamed owner has exactly one use by address. Recover the
// complete link from the Ref and the actual argument span. Number
// the columns afresh from the drops, including unused whole values.
fn temporary_borrows(file: &File, f: &Function, proof: &Proof) -> Result<()> {
    use history::Holder;
    let h = &proof.observed;
    let mut loans = proof.loans.temporaries();
    let mut slot = f.bindings.len();
    let mut statements = f.discards.iter().map(|(s, _)| s).peekable();
    for (k, e) in h.events.iter().enumerate() {
        match e.action {
            Drop {
                cause: Cause::Discard,
                ..
            } => {
                statements.next();
                slot += 1;
            }
            Unused { .. } => {
                statements.next();
            }
            _ => {}
        }
        let Borrow {
            source,
            receipt,
            access,
            field: None,
        } = e.action
        else {
            continue;
        };
        if source.slot < f.bindings.len() {
            continue;
        }
        let (issue, span, drop_span) = loans.next().context("missing temporary")?;
        let stmt = statements.peek().context("missing temporary statement")?;
        let semicolon = file
            .range(stmt.end - 1, stmt.end)
            .context("missing terminator")?;
        ensure!(
            file.exact(semicolon, drop_span)
                && file.snippet(semicolon) == ";"
                && stmt.start <= source.token.start
                && source.token.end <= semicolon.start,
            "wrong temporary statement"
        );
        let loan = h.shared.loans.get(&k).context("missing temporary loan")?;
        ensure!(
            k == issue
                && source.slot == slot
                && loan.owner == slot
                && access.direct_shared()
                && h.shared.slices.contains(&issue)
                && loan.receipt == receipt
                && receipt < k
                && file.exact(source.token, span),
            "wrong temporary"
        );
        let owner = &h.events[receipt];
        let Call {
            args,
            result: Kind::STRING,
            ..
        } = &owner.action
        else {
            bail!("wrong temporary source")
        };
        let [Input::From(read)] = args[..] else {
            bail!("missing clone receiver")
        };
        ensure!(
            owner.row == e.row
                && receipt + 1 == k
                && read < receipt
                && matches!(h.events[read].action,Borrow {access,..} if access.kind == BorrowKind::Shared)
                && matches!(h.events[receipt-1].action, Complete {call} if call==receipt),
            "wrong temporary source"
        );
        let call = h.shared.arguments.get(&k).context("missing argument")?.call;
        let Some(history::Event {
            action:
                Call {
                    args,
                    result: Kind::UNIT,
                    ..
                },
            ..
        }) = h.events.get(call)
        else {
            bail!("missing slice consumer")
        };
        let [Input::From(receiver), Input::From(slice)] = args[..] else {
            bail!("expected two inputs")
        };
        ensure!(
            receiver < read
                && slice == k
                && k + 2 == call
                && matches!(h.events[receiver].action, Borrow { access, .. } if access.kind==BorrowKind::Reserved)
                && matches!(h.events[k+1].action, Complete { call:c } if c==call),
            "slice and receiver order"
        );
        let input = proof
            .loans
            .formals
            .iter()
            .find(|v| v.call == call && v.argument == 1)
            .context("missing slice input")?;
        ensure!(file.exact(source.token, input.span), "wrong slice link");
        for (operand, consumer) in [(read, receipt), (receiver, call), (k, call)] {
            let end = h
                .shared
                .ends
                .iter()
                .find(|d| d.issue == operand)
                .and_then(|e| e.last())
                .context("missing call end")?;
            ensure!(
                end.after == consumer - 1
                    && end.by
                        == (Holder::Argument {
                            operand,
                            call: consumer
                        }),
                "wrong end at clone or push_str"
            );
        }
        let end = h.events.get(call + 1).context("missing temporary drop")?;
        ensure!(
            end.row == semicolon.last
                && matches!(end.action, Drop { cause:Cause::Discard, value } if value==receipt)
                && !h.gaps.iter().any(|g| receipt < g.cut && g.cut <= call + 1),
            "wrong temporary disposal"
        );
    }
    ensure!(loans.next().is_none(), "unaccounted temporary");
    Ok(())
}

// Apply the actual early effects between the first instruction
// that can discharge a loan and the chosen entry. At each step
// check that only the permitted test instructions intervene.
pub(super) fn compiler_edges(
    tcx: rustc_middle::ty::TyCtxt<'_>,
    def: rustc_hir::def_id::LocalDefId,
    paths: &crate::steps::Paths<Proof>,
) -> Result<()> {
    use rustc_borrowck::consumers::{BorrowIndex, Borrows};
    use rustc_middle::mir::{BasicBlock, Location, TerminatorKind};
    use rustc_mir_dataflow::Analysis;
    let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
    dates::verify(&facts, paths)?;
    let mut analysis = None;
    let location = |[block, statement_index]: [usize; 2]| -> Result<Location> {
        ensure!(block < facts.body.basic_blocks.len(), "missing loan block");
        Ok(Location {
            block: BasicBlock::from_usize(block),
            statement_index,
        })
    };
    for path in paths.iter() {
        let proof = &path.value;
        let d = &proof.loans.instructions;
        // A restriction on the old value of a pointer can end at
        // the store itself even when a derived value is read later.
        // Identify the index by its reserve, and demand a compiler
        // kill at the primary effect, never on the following edge.
        for end in &proof.observed.shared.ends {
            let Some(last) = end.last() else { continue };
            let at = || {
                d.points
                    .get(last.after)
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|i| d.path.get(i))
                    .context("missing boundary date")
            };
            match last.by {
                history::Holder::Parameter { .. } => {
                    let pos = location(*at()?)?;
                    let block = &facts.body[pos.block];
                    ensure!(
                        pos.statement_index == block.statements.len()
                            && matches!(block.terminator().kind, TerminatorKind::Return),
                        "missing Return at parameter end"
                    );
                }
                history::Holder::Replaced { slot, .. } => {
                    let reserve = proof
                        .loans
                        .issues
                        .get(&end.issue)
                        .context("missing reserve")?;
                    let (n, _, loan) = facts
                        .borrow_set
                        .location_map()
                        .get_full(&location(reserve.reserve)?)
                        .context("no loan at reserve")?;
                    let base = loan.borrowed_place();
                    let pos = location(*at()?)?;
                    let statement = facts.body[pos.block]
                        .statements
                        .get(pos.statement_index)
                        .context("missing assignment instruction")?;
                    let rustc_middle::mir::StatementKind::Assign(a) = &statement.kind else {
                        bail!("missing shallow write")
                    };
                    ensure!(
                        !base.projection.is_empty()
                            && a.0.as_local() == Some(base.local)
                            && d.named.get(&slot) == Some(&base.local.index()),
                        "replacement of another pointer"
                    );
                    let table = facts
                        .location_table
                        .as_ref()
                        .context("missing location table")?;
                    let raw = facts.input_facts.as_ref().context("missing facts")?;
                    ensure!(
                        raw.loan_killed_at
                            .contains(&(BorrowIndex::from_usize(n), table.mid_index(pos))),
                        "missing primary effect at replacement"
                    );
                }
                _ => (),
            }
        }
        probes::verify(&facts, proof)?;
        let edges: BTreeMap<_, _> = proof.loans.ends.iter().map(|e| (e.issue, e)).collect();
        for end in &proof.observed.shared.ends {
            let [first, entry] = match end.point {
                history::End::Entry { turn, .. } => {
                    let &[first, entry] = d.switches.get(turn).context("missing candidate")?;
                    if first == entry {
                        continue;
                    }
                    if proof
                        .observed
                        .turns
                        .get(turn)
                        .context("missing decision")?
                        .trial
                        .as_ref()
                        .is_none_or(|trial| !trial.comparisons())
                    {
                        let at = location(*d.path.get(first).context("no candidate date")?)?;
                        let b = &facts.body[at.block];
                        ensure!(
                            entry == first + 1
                                && at.statement_index == 0
                                && b.statements.is_empty()
                                && matches!(b.terminator().kind,TerminatorKind::FalseEdge{real_target,..}
                            if d.path.get(entry)==Some(&[real_target.index(),0])),
                            "wrong empty candidate"
                        );
                    }
                    [first, entry]
                }
                history::End::Use(last) => {
                    let Some(span) = probes::inspection(proof, last.after) else {
                        continue;
                    };
                    span
                }
            };
            ensure!(
                first > 0 && first <= entry && entry < d.path.len(),
                "wrong entrance dates"
            );
            let witness = proof.loans.issues.get(&end.issue).context("missing loan")?;
            let n = facts
                .borrow_set
                .location_map()
                .get_index_of(&location(witness.reserve)?)
                .context("missing compiler loan")?;
            let analysis = analysis.get_or_insert_with(|| {
                Borrows::new(
                    tcx,
                    &facts.body,
                    &facts.region_inference_context,
                    &facts.borrow_set,
                )
            });
            let loan = BorrowIndex::from_usize(n);
            let mut live = analysis.bottom_value(&facts.body);
            live.insert(loan);
            let mut date = first;
            while date < entry {
                let at = location(d.path[date])?;
                let block = &facts.body[at.block];
                if let Some(s) = block.statements.get(at.statement_index) {
                    analysis.apply_early_statement_effect(&mut live, s, at);
                } else {
                    analysis.apply_early_terminator_effect(&mut live, block.terminator(), at);
                }
                if !live.contains(loan) {
                    break;
                }
                date += 1;
            }
            let edge = edges.get(&end.issue).context("missing compiler edge")?;
            ensure!(
                edge.after == d.path[date - 1] && edge.before == d.path[date],
                "wrong side of empty candidate or comparison"
            );
        }
    }
    Ok(())
}

pub(super) fn verify(
    file: &File,
    f: &Function,
    proof: &Proof,
    future: &Continuations,
) -> Result<()> {
    temporary_borrows(file, f, proof)?;
    projected_addresses(file, f, proof)?;
    results(file, proof)?;
    arguments(&proof.observed)?;
    holders::verify(file, f, proof, future)
}
