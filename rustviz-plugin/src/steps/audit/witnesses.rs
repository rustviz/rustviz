//! Check the claims about references against the compiler witnesses
//! retained before the drawing. Read each operand by position, even
//! when several actuals have the very same origin.
mod dates;
mod holders;
pub(super) use holders::Continuations;

use super::*;
use crate::steps::{
    history::{Action::*, BorrowKind, Cause, History, Input, Loss, Mode, Origin, State, Waiting},
    replay::Proof,
    words::Ground,
};
use std::cmp::Reverse;

pub(super) use crate::steps::replay::sources;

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
            parameters,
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
        let mut expected = crate::steps::history::RequiredInput::direct(requires);
        let mut cells = a.stored.iter();
        for input in requires.iter().filter(|r| r.stored) {
            let key = parameters
                .last()
                .and_then(|row| row.first())
                .context("unmatched output position")?;
            let row = parameters
                .get(input.position)
                .context("missing stored operand")?;
            ensure!(
                *key != 0 && row.contains(key),
                "independent result position"
            );
            for (cell, _) in row.iter().enumerate().filter(|(_, p)| *p == key) {
                let actual = cells.next().context("missing stored position")?;
                ensure!(
                    actual.argument == input.position
                        && actual.cell == cell
                        && file.exact(input.site, actual.span),
                    "wrong stored argument"
                );
            }
        }
        ensure!(cells.next().is_none(), "unmatched stored input");
        let needed = a.result.map(|r| {
            // A formal forced to be static cannot require a local loan.
            let mut set = sources(&a.outlives, r);
            for permanent in sources(&a.outlives, 0) {
                set.remove(&permanent);
            }
            set
        });
        while let Some(input) = inputs.next_if(|v| v.call == a.call) {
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
                    || matches!(result, Kind::Shared(_)) && !requires.is_empty(),
                "unexpected reference operation"
            );
            let supplier = if standard {
                let [Input::From(k)] = args[..] else {
                    bail!("string argument")
                };
                match &h.events[k].action {
                    Read { source, .. } | Borrow { source, .. } => Some(source.slot),
                    Compute {
                        result: Kind::Shared(Ground::String),
                        ..
                    } if elements::operand(&h.events[k].action).is_some() => None,
                    Call {
                        result: Kind::Shared(Ground::String),
                        ..
                    } if calls.contains(&k) => None,
                    _ => bail!("missing String receiver"),
                }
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
        let Call {
            args,
            format,
            views,
            ..
        } = &e.action
        else {
            continue;
        };
        for (position, input) in args.iter().enumerate() {
            let Input::From(k) = *input.address(&h.events) else {
                continue;
            };
            let mut issues = Vec::new();
            let origin = match h.events[k].action {
                Borrow { receipt, .. } => {
                    issues.push(k);
                    if format.is_some()
                        || matches!(views.get(&position), Some(history::View::Pointer))
                    {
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
        Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => &[],
        Origin::Result(call) => h
            .shared
            .results
            .get(call)
            .context("missing result issues")?,
    })
}

// Compare a loan with the earliest incompatible operation ahead.
// Working backwards, a read changes the answer for an exclusive
// loan only. A write changes both answers. Keep the event that
// caused the conflict even when the visible dot belongs to a later
// part of the same operation.
fn effects(h: &History) -> BTreeMap<Id, (Id, Loss)> {
    let mut any = BTreeMap::new();
    let mut writes = BTreeMap::new();
    let mut conflicts = BTreeMap::new();
    for (i, e) in h.events.iter().enumerate().rev() {
        let (slot, loss) = match e.action {
            Borrow { source, access, .. } => {
                let slot = source.slot;
                let (future, cause) = match access.kind {
                    BorrowKind::Shared => (&writes, Loss::SharedBorrow(i)),
                    BorrowKind::Mutable => (&any, Loss::Borrow(i)),
                    BorrowKind::Reserved => {
                        any.insert(slot, (i, Loss::Reservation(i)));
                        continue;
                    }
                };
                if let Some(&hit) = future.get(&slot) {
                    conflicts.insert(i, hit);
                }
                (slot, cause)
            }
            Call { ref args, .. } => {
                for input in args {
                    let Input::From(k) = *input.address(&h.events) else {
                        continue;
                    };
                    if let Borrow { source, access, .. } = h.events[k].action {
                        if access.kind == BorrowKind::Reserved {
                            if !h.events[k + 1..i].iter().any(|e| {
                                matches!(
                                e.action, Write {target,..} if target.slot==source.slot)
                            }) {
                                if let Some(&later) = any.get(&source.slot) {
                                    conflicts.insert(k, later);
                                }
                            }
                            any.insert(source.slot, (i, Loss::Activation(i)));
                            writes.insert(source.slot, (i, Loss::Activation(i)));
                        }
                    }
                }
                continue;
            }
            Read {
                source,
                mode: Mode::Move,
                ..
            } => (source.slot, Loss::Move(i)),
            Read {
                source,
                mode: Mode::Update,
                ..
            }
            | Load {
                source,
                implicit: true,
                ..
            } => (source.slot, Loss::Update(i + 2)),
            Read { source, .. } | Load { source, .. } => (source.slot, Loss::Read(i)),
            Drop {
                cause: Cause::Replace(slot),
                ..
            } => (slot, Loss::Replace(i)),
            Write { target, .. } if h.shared.references.contains_key(&i) => {
                // After a new installation, using the pointer says
                // nothing about access through the former pointer.
                writes.remove(&target.slot);
                any.remove(&target.slot);
                continue;
            }
            Write { target, .. } | Store { target, .. } | DropThrough { target, .. } => {
                (target.slot, Loss::Replace(i))
            }
            _ => continue,
        };
        any.insert(slot, (i, loss));
        if matches!(loss, Loss::Borrow(_) | Loss::Move(_) | Loss::Replace(_)) {
            writes.insert(slot, (i, loss));
        }
    }
    conflicts
}

// A cut is before the event at its index. Within one closing brace
// storage ends in reverse declaration order. Compare all causes in
// this order, including changes with identical printed line numbers.
fn losses(f: &Function, h: &History) -> Result<()> {
    if h.shared.references.is_empty() && h.shared.blocked.is_empty() {
        return Ok(());
    }
    let mut closes = BTreeMap::new();
    for c in &h.closes {
        for &slot in &c.slots {
            ensure!(closes.insert(slot, c).is_none(), "repeated close");
        }
    }
    let moved = h
        .events
        .iter()
        .filter_map(|e| match e.action {
            Read {
                mode: Mode::Move,
                receipt,
                ..
            } => Some(receipt),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let mut later = BTreeMap::new();
    let changes = effects(h);
    for (&id, value) in h.shared.references.iter().rev() {
        let mut first = None;
        let mut conflicts = Vec::new();
        let stop = closes.get(&value.slot).context("missing reference close")?;
        // A moved pointer is no longer a candidate for extension
        // from this name. Its new holder has its own receipt.
        let until = later.insert(value.slot, id).unwrap_or(stop.cut);
        if !moved.contains(&id) {
            for issue in holders::chain(h, issues(h, &value.origin)?)? {
                let owner = h.shared.loans[&issue].owner;
                let end = closes.get(&owner).context("missing owner close")?;
                let (order, loss) = match changes.get(&issue) {
                    Some(&(i, reason)) if i < until => ((i, usize::MAX, Reverse(0)), reason),
                    _ if !matches!(f.bindings[owner].ty, Kind::Mutable(_) | Kind::Shared(_))
                        && end.cut <= until
                        && end.block.end < stop.block.end =>
                    {
                        ((end.cut, end.block.end, Reverse(owner)), Loss::Close(owner))
                    }
                    _ => continue,
                };
                conflicts.push((issue, loss));
                if first.is_none_or(|(k, _, _)| order < k) {
                    first = Some((order, issue, loss));
                }
            }
        }
        conflicts.sort_by_key(|p| p.0);
        // Several selected operands can reborrow one mutable
        // pointer. Its original issue still has just one loss.
        conflicts.dedup();
        ensure!(value.conflicts == conflicts, "wrong conflicts");
        let parent = first.and_then(|(_, issue, _)| {
            matches!(value.origin, Origin::Issue(head) if head != issue).then_some(issue)
        });
        ensure!(
            value.lost == first.map(|(_, _, loss)| loss) && value.ancestor == parent,
            "wrong first loss"
        );
    }
    for gap in &h.gaps {
        for answer in &gap.slots {
            let lost = match answer.state {
                State::Full(k) => h.shared.references.get(&k).and_then(|v| v.lost),
                _ => None,
            };
            let occurred = |loss: &Loss| match *loss {
                Loss::Close(owner) => {
                    let block = closes[&owner].block;
                    gap.inline
                        .map_or(block.last < gap.first, |byte| block.end <= byte)
                }
                Loss::Activation(k)
                | Loss::Move(k)
                | Loss::Replace(k)
                | Loss::Borrow(k)
                | Loss::SharedBorrow(k)
                | Loss::Read(k)
                | Loss::Reservation(k)
                | Loss::Update(k) => k < gap.cut,
            };
            let interior = match answer.state {
                State::Full(receipt) => h.shared.blocked.get(&receipt),
                _ => None,
            };
            let past = interior
                .filter(|b| match b.bridge {
                    Some(at) => at < gap.cut,
                    None => occurred(&b.cause),
                })
                .map(|b| b.cause)
                .or_else(|| lost.filter(occurred));
            ensure!(
                answer.invalid == past,
                "wrong loss at gap (wrong cause or date of expiry)"
            );
        }
    }
    Ok(())
}

// Read the field projection retained on the MIR Ref. Check both
// underlined tokens, ignoring grouping and comments inside its span.
// A later shared reborrow has only Deref, so it cannot provide a
// second instance of this projection.
fn returned_field(file: &File, f: &Function, proof: &Proof) -> Result<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};

    let mut actual = proof.loans.fields();
    for e in &proof.observed.events {
        let Read {
            source,
            mode: Mode::Field(field),
            ..
        } = &e.action
        else {
            continue;
        };
        let (local, index, span) = actual.next().context("missing field instruction")?;
        ensure!(
            index == field.index
                && source.slot < f.parameters
                && local == source.slot + 1
                && matches!(f.bindings[source.slot].ty, Kind::Shared(_)),
            "wrong projected field"
        );
        let outer = file.site(span).context("missing address span")?;
        let mut offset = outer.start;
        let mut parts = Vec::new();
        for t in tokenize(file.snippet(outer), FrontmatterAllowed::No) {
            let start = offset;
            offset += t.len as usize;
            if matches!(
                t.kind,
                K::Whitespace
                    | K::BlockComment { .. }
                    | K::LineComment { .. }
                    | K::OpenParen
                    | K::CloseParen
            ) {
                continue;
            }
            parts.push(file.range(start, offset).context("missing address token")?);
        }
        let [ampersand, base, dot, last] = parts[..] else {
            bail!("expected shared field address")
        };
        ensure!(
            file.snippet(ampersand) == "&"
                && base == source.token
                && last == field.token
                && file.snippet(dot) == "."
                && rustc_parse::lexer::nfc_normalize(file.snippet(base).trim_start_matches("r#"))
                    .as_str()
                    == f.bindings[source.slot].name
                && file.snippet(last) == field.name,
            "wrong field tokens"
        );
        // The address instruction can span several lines. The
        // parameter is read where its name occurs, even if the field
        // token or the end of the grouping is on a later line.
        ensure!(e.row == base.first, "wrong field date");
    }
    ensure!(actual.next().is_none(), "unexplained field instruction");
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

// When an empty pattern candidate stands between the switch and
// the chosen arm, either edge gives the same visible entrance.
// Incoming demand has already been checked at the switch. Rustc's
// early effect removes loans independently. Apply it to this one
// loan at the candidate. No statement there can change the set.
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
        if !d.switches.iter().any(|[a, b]| a != b) {
            continue;
        }
        let edges: BTreeMap<_, _> = proof.loans.ends.iter().map(|e| (e.issue, e)).collect();
        for end in &proof.observed.shared.ends {
            let history::End::Entry { turn, .. } = end.point else {
                continue;
            };
            let [first, entry] = d.switches[turn];
            if first == entry {
                continue;
            }
            let at = location(d.path[first])?;
            let b = &facts.body[at.block];
            ensure!(
                entry == first + 1
                    && at.statement_index == 0
                    && b.statements.is_empty()
                    && matches!(b.terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
                        if d.path[entry] == [real_target.index(), 0]),
                "wrong empty candidate"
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
            analysis.apply_early_terminator_effect(&mut live, b.terminator(), at);
            let edge = edges.get(&end.issue).context("missing compiler edge")?;
            ensure!(
                live.contains(loan) == (edge.after == d.path[first]),
                "wrong side of empty candidate"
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
    returned_field(file, f, proof)?;
    results(file, proof)?;
    arguments(&proof.observed)?;
    holders::verify(file, f, proof, future)?;
    losses(f, &proof.observed)
}
