//! A closed expression whose address is in a promoted body.
//! See 84-promoted.md. There is no evaluation of Rust constants here.
use super::*;
use crate::steps::{File, Site};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use std::collections::{BTreeMap, BTreeSet};

use rustc_span::Span;

#[derive(Clone, Copy)]
pub(in crate::steps) enum Address {
    Written,
    Pointer,
    Formatting,
    Comparison(Span),
}

pub(in crate::steps) struct Promotion {
    pub source: Span,
    pub load: Location,
    pub address: Location,
    pub token: Site,
    /// The calculation may be just the tail of a printed block.
    /// Preserve its own interval for the overflow checks.
    printed_tail: Option<Site>,
    pub steps: Vec<Calculation>,
    pub pointer: Option<(Site, bool)>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(in crate::steps) enum Product {
    Tuple,
    Variant(rustc_hir::def_id::DefId),
}

#[derive(Debug, Clone, Copy)]
pub(in crate::steps) enum Ingredient {
    Token(Site),
    Step(usize),
}

#[derive(Debug, Clone)]
pub(in crate::steps) struct Calculation {
    pub product: Option<Product>,
    pub site: Site,
    pub operator: Op,
    pub kind: Kind,
    pub result: Kind,
    /// None for a literal, otherwise the earlier calculation it consumes.
    pub args: Vec<Ingredient>,
}

// In formatting rustc supplies the address. At an explicit borrow,
// the only tokens outside the closed value must be its address
// operator, parentheses and trivia.
fn source_of(file: &File, token: Site, root: Site, explicit: bool) -> bool {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    if !explicit {
        // The reader of the typed argument independently requires
        // precisely the tail expression at the end of this interval.
        return token.start <= root.start && root.end <= token.end;
    }
    if root.start <= token.start || root.end > token.end {
        return false;
    }
    let tokens = |s: &str| {
        tokenize(s, FrontmatterAllowed::No)
            .filter_map(|t| match t.kind {
                K::Whitespace | K::LineComment { .. } | K::BlockComment { .. } => None,
                k => Some(k),
            })
            .collect::<Vec<_>>()
    };
    let left = tokens(&file.text[token.start..root.start]);
    let right = tokens(&file.text[root.end..token.end]);
    left.len() == right.len() + 1
        && left.iter().filter(|k| **k == K::OpenParen).count() == right.len()
        && left.contains(&K::And)
        && right.iter().all(|k| *k == K::CloseParen)
}

fn scalar<'tcx>(tcx: TyCtxt<'tcx>, t: Ty<'tcx>) -> Option<Kind> {
    lowered::scalar(tcx, t).filter(|k| *k != Kind::UNIT)
}

fn set<'a, 'tcx>(s: &'a mir::Statement<'tcx>) -> Option<(Local, &'a R<'tcx>)> {
    let S::Assign(pair) = &s.kind else {
        return None;
    };
    Some((pair.0.as_local()?, &pair.1))
}

impl Promotion {
    pub(in crate::steps) fn product(&self) -> bool {
        self.steps.last().is_some_and(|step| step.product.is_some())
    }

    pub(in crate::steps) fn folded(&self) -> bool {
        self.printed_tail.is_some() || self.product()
    }

    pub(in crate::steps) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        facts: &BodyWithBorrowckFacts<'tcx>,
        load: Location,
        address: Location,
        expected: Local,
        origin: Address,
    ) -> Option<Self> {
        let outer = &facts.body;
        let (dest, R::Use(O::Constant(c))) =
            set(outer[load.block].statements.get(load.statement_index)?)?
        else {
            return None;
        };
        let mir::Const::Unevaluated(u, ty) = c.const_ else {
            return None;
        };
        let body = facts.promoted.get(u.promoted?)?;
        let (to, R::Ref(_, mir::BorrowKind::Shared, place)) = set(outer[address.block]
            .statements
            .get(address.statement_index)?)?
        else {
            return None;
        };
        if place.local != dest || !matches!(place.projection.as_ref(), [mir::ProjectionElem::Deref])
        {
            return None;
        }
        let at = outer.source_info(address).span;
        // In an assertion all instructions for &$left (or &$right)
        // must share that definition-site span. Its argument comes
        // from the private tuple and the promoted root below.
        let source = match origin {
            Address::Comparison(s) => s,
            _ => at,
        };
        let token = file.original_site(source)?;
        let same_borrow = |s| match origin {
            Address::Comparison(_) => at == s && at.from_expansion(),
            _ => file.original_site(s) == Some(token),
        };
        let same = |t| tcx.erase_and_anonymize_regions(t) == tcx.erase_and_anonymize_regions(ty);
        if u.def != outer.source.def_id()
            || !u.args.is_empty()
            || c.user_ty.is_some()
            || body.arg_count != 0
            || body.basic_blocks.len() != 1
            || dest != expected
            || outer.local_decls[dest].is_user_variable()
            || dest.index() <= outer.arg_count
            || !same(outer.local_decls[dest].ty)
            || !same(outer.local_decls[to].ty)
            || !same(body.return_ty())
            || !same_borrow(body.span)
            || !same_borrow(outer.source_info(load).span)
        {
            return None;
        }
        let ty::Ref(_, result, mir::Mutability::Not) = *ty.kind() else {
            return None;
        };
        let block = &body[mir::START_BLOCK];
        let (last, values) = block.statements.split_last()?;
        let (output, R::Ref(_, mir::BorrowKind::Shared, borrowed)) = set(last)? else {
            return None;
        };
        let root = borrowed.as_local()?;
        if output != mir::RETURN_PLACE
            || !matches!(block.terminator().kind, T::Return)
            || body.local_decls.len() != block.statements.len()
            || !same_borrow(last.source_info.span)
            || tcx.erase_and_anonymize_regions(body.local_decls[root].ty)
                != tcx.erase_and_anonymize_regions(result)
        {
            return None;
        }
        // With a second shared address, peel its pointer (and any
        // reborrow) off the back. Its target uses exactly the same
        // decoder and source checks as a single written address.
        let mut fresh = BTreeSet::from([output]);
        let (root, values, pointer) = if matches!(origin, Address::Pointer) {
            let ty::Ref(_, target, mir::Mutability::Not) = *result.kind() else {
                return None;
            };
            let mut place = root;
            let mut prefix = values;
            let mut again = false;
            let inner = loop {
                let (s, rest) = prefix.split_last()?;
                let (to, R::Ref(_, mir::BorrowKind::Shared, p)) = set(s)? else {
                    return None;
                };
                if to != place
                    || !fresh.insert(to)
                    || tcx.erase_and_anonymize_regions(body.local_decls[place].ty)
                        != tcx.erase_and_anonymize_regions(result)
                    || !source.contains(s.source_info.span)
                {
                    return None;
                }
                prefix = rest;
                if let Some(base) = p.as_local() {
                    if tcx.erase_and_anonymize_regions(body.local_decls[base].ty)
                        != tcx.erase_and_anonymize_regions(target)
                    {
                        return None;
                    }
                    place = base;
                    break file.original_site(s.source_info.span)?;
                }
                if again
                    || !matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref])
                    || !same_borrow(s.source_info.span)
                {
                    return None;
                }
                place = p.local;
                again = true;
            };
            (place, prefix, Some((inner, again)))
        } else {
            (root, values, None)
        };
        let written = pointer.map_or(token, |(site, _)| site);
        let decoder = Decoder {
            tcx,
            body,
            counts: &[],
            checks: false,
            path: &[],
        };
        let mut unused = BTreeMap::new();
        let mut steps = Vec::new();
        let mut values = values.iter();
        while let Some(stmt) = values.next() {
            let site = file.original_site(stmt.source_info.span)?;
            if site.start < written.start || site.end > written.end {
                return None;
            }
            let (mut local, value) = set(stmt)?;
            if !fresh.insert(local) {
                return None;
            }
            let mut take = |arg: &O<'tcx>| match arg {
                O::Constant(c)
                    if c.user_ty.is_none() && matches!(c.const_, mir::Const::Val(..)) =>
                {
                    file.original_site(c.span).map(Ingredient::Token)
                }
                O::Move(place) | O::Copy(place) => {
                    unused.remove(&place.as_local()?).map(Ingredient::Step)
                }
                _ => None,
            };
            let mut product = None;
            let (operator, kind, result, args) = match value {
                R::Aggregate(constructor, args) => {
                    let result = body.local_decls[local].ty;
                    lowered::aggregate::check(
                        tcx,
                        body,
                        result,
                        constructor,
                        &args.raw,
                        stmt.source_info.span,
                    )
                    .ok()?;
                    product = Some(match (&**constructor, *result.kind()) {
                        (mir::AggregateKind::Tuple, ty::Tuple(_)) => Product::Tuple,
                        (mir::AggregateKind::Adt(_, i, ..), ty::Adt(d, _)) => {
                            Product::Variant(d.variant(*i).def_id)
                        }
                        _ => return None,
                    });
                    let args = args.iter().map(take).collect::<Option<Vec<_>>>()?;
                    (Op::Literal, result, result, args)
                }
                R::Use(arg @ O::Constant(c)) if local == root && steps.is_empty() => {
                    (Op::Literal, c.const_.ty(), c.const_.ty(), vec![take(arg)?])
                }
                R::UnaryOp(_, arg) => {
                    let g = decoder.direct(value, true)?;
                    (g.operator, g.input, g.result, vec![take(arg)?])
                }
                R::BinaryOp(code, pair) => {
                    let g = decoder.direct(value, true)?;
                    if matches!(
                        code,
                        B::AddWithOverflow | B::SubWithOverflow | B::MulWithOverflow
                    ) {
                        let part = values.next()?;
                        let (next, R::Use(v)) = set(part)? else {
                            return None;
                        };
                        if !fresh.insert(next)
                            || !field(v, local, 0, g.result)
                            || body.local_decls[local].ty
                                != Ty::new_tup(tcx, &[g.result, tcx.types.bool])
                            || part.source_info.span != stmt.source_info.span
                        {
                            return None;
                        }
                        local = next;
                    }
                    (
                        g.operator,
                        g.input,
                        g.result,
                        vec![take(&pair.0)?, take(&pair.1)?],
                    )
                }
                _ => return None,
            };
            if tcx.erase_and_anonymize_regions(body.local_decls[local].ty)
                != tcx.erase_and_anonymize_regions(result)
            {
                return None;
            }
            unused.insert(local, steps.len());
            // A string literal is itself a shared reference. This one
            // promotion contains no named access, even though its
            // address has two lifetime positions.
            let value = |t: Ty<'tcx>| {
                if product.is_some() {
                    lowered::classify(tcx, file, t, stmt.source_info.span).ok()
                } else if operator == Op::Literal
                    && !matches!(origin, Address::Written | Address::Pointer)
                    && matches!(*t.kind(),ty::Ref(_,v,mir::Mutability::Not) if v.is_str())
                {
                    Some(Kind::STR)
                } else {
                    scalar(tcx, t)
                }
            };
            steps.push(Calculation {
                product,
                site,
                operator,
                args,
                kind: value(kind)?,
                result: value(result)?,
            });
        }
        if unused.len() != 1
            || unused.remove(&root)? + 1 != steps.len()
            || !source_of(
                file,
                written,
                steps.last()?.site,
                matches!(origin, Address::Written | Address::Pointer),
            )
        {
            return None;
        }
        let printed_tail = match origin {
            Address::Formatting | Address::Comparison(_) if steps.last()?.site != token => {
                Some(steps.last()?.site)
            }
            _ => None,
        };
        Some(Self {
            source,
            printed_tail,
            load,
            address,
            token,
            steps,
            pointer,
        })
    }
}

/// rustc leaves checks in the original graph even when it has
/// promoted the last numerical result. Check closure under all uses
/// and definitions. No private value may cross between two inputs.
pub(super) fn diagnostics<'a>(
    d: &Decoder<'_, '_>,
    file: &File,
    promotions: impl Iterator<Item = &'a Promotion>,
) -> Check<BTreeMap<Location, Location>> {
    use mir::visit::{PlaceContext, Visitor};
    #[derive(Default)]
    struct Touches(Vec<Local>);
    impl<'tcx> Visitor<'tcx> for Touches {
        fn visit_local(&mut self, l: Local, _: PlaceContext, _: Location) {
            self.0.push(l);
        }
    }
    let b = d.body;
    let mut paid = BTreeMap::new();
    // The source intervals of distinct closed inputs are disjoint.
    // A statement is selected by containment, never by its first byte.
    let mut sites = BTreeMap::new();
    for p in promotions {
        if sites
            .insert(p.printed_tail.unwrap_or(p.token).bounds(), p)
            .is_some()
        {
            return Err((UnsupportedValue, b.span));
        }
    }
    if sites.is_empty() {
        return Ok(paid);
    }
    if !sites.values().zip(sites.values().skip(1)).all(|(a, b)| {
        a.printed_tail.unwrap_or(a.token).end <= b.printed_tail.unwrap_or(b.token).start
    }) {
        return Err((UnsupportedValue, b.span));
    }
    let mut used = BTreeMap::new();
    let mut storage = BTreeMap::new();
    let mut defined = BTreeMap::new();
    let mut loaded = BTreeSet::new();
    let mut seen = Touches::default();
    for &loc in d.path {
        let at = b.source_info(loc).span;
        let invalid = (UnsupportedValue, at);
        let bb = &b[loc.block];
        let statement = bb.statements.get(loc.statement_index);
        if let Some(S::StorageLive(l) | S::StorageDead(l)) = statement.map(|s| &s.kind) {
            *storage.entry(*l).or_insert(0) += 1;
            continue;
        }
        let Some(site) = file.original_site(at) else {
            continue;
        };
        let Some((_, &input)) = sites.range(..=(site.start, usize::MAX)).next_back() else {
            continue;
        };
        if site.end > input.printed_tail.unwrap_or(input.token).end {
            continue;
        }
        if input.load == loc {
            loaded.insert(loc);
            continue;
        }
        // Once the address has arrived only an ordinary use can
        // follow. The enclosing readers check those instructions.
        if input.address == loc || at.from_expansion() || loaded.contains(&input.load) {
            continue;
        }
        seen.0.clear();
        let dest = if let Some(s) = statement {
            let (local, value) = set(s).ok_or(invalid)?;
            if !matches!(value, R::UnaryOp(..) | R::BinaryOp(..) | R::Use(_)) {
                return Err(invalid);
            }
            let t = b.local_decls[local].ty;
            if local.index() <= b.arg_count
                || b.local_decls[local].is_user_variable()
                || !(scalar(d.tcx, t).is_some()
                    || matches!(t.kind(),ty::Tuple(ts) if ts.len()==2 && ts[0].is_integral() && ts[1].is_bool()))
            {
                return Err(invalid);
            }
            // Visit the sources before declaring this assignment.
            seen.visit_rvalue(value, loc);
            Some(local)
        } else {
            let term = bb.terminator();
            let T::Assert {
                msg,
                expected: false,
                ..
            } = &term.kind
            else {
                return Err(invalid);
            };
            if !matches!(
                **msg,
                A::Overflow(..) | A::OverflowNeg(_) | A::DivisionByZero(_) | A::RemainderByZero(_)
            ) {
                return Err(invalid);
            }
            seen.visit_terminator(term, loc);
            None
        };
        for &local in &seen.0 {
            if defined.get(&local) != Some(&input.load) {
                return Err(invalid);
            }
            *used.entry(local).or_insert(0) += 1;
        }
        if let Some(l) = dest {
            if defined.insert(l, input.load).is_some() {
                return Err(invalid);
            }
            used.insert(l, 1);
        }
        paid.insert(loc, input.load);
    }
    if used
        .into_iter()
        .any(|(l, n)| n + storage.get(&l).copied().unwrap_or(0) != d.counts[l.index()])
    {
        return Err((UnsupportedValue, b.span));
    }
    Ok(paid)
}
