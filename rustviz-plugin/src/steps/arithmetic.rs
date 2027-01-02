//! Recognize compiler checks as closed sequences on the normal path.
//! Only the last assignment produces a value for the lesson. Earlier
//! statements in the same sequence are evidence, never extra reads.
pub(super) mod promoted;

use super::{history::Operator as Op, lowered, Check, Kind, Reason::UnsupportedValue};
use rustc_middle::{
    mir::{
        self, AssertKind as A, BinOp as B, Body, Local, Location, Operand as O, PlaceElem,
        Rvalue as R, StatementKind as S, TerminatorKind as T, UnOp,
    },
    ty::{self, Ty, TyCtxt},
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Program {
    pub steps: HashMap<Location, Step>,
    pub bounds: lowered::bounds::Bounds,
}

#[derive(Clone)]
pub(super) enum Step {
    Diagnostic,
    Compute {
        operator: Op,
        // With checked addition the operands are in the pair
        // instruction, while the destination consumes field zero.
        source: Location,
        // A signed division tests its dividend before computing.
        // The first access matters to an earlier mutable borrow.
        first_left: Location,
        kind: Kind,
        result: Kind,
    },
}

struct Decoder<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    counts: &'a [usize],
    checks: bool,
    path: &'a [Location],
}

#[derive(Clone, Copy)]
struct Set<'a, 'tcx> {
    dst: Local,
    output: Ty<'tcx>,
    value: &'a R<'tcx>,
}

struct Group<'tcx> {
    len: usize,
    operator: Op,
    input: Ty<'tcx>,
    result: Ty<'tcx>,
    // Indices in this group. source contains the operands of
    // the operation. first_left is the first use of its left
    // operand, including uses in checks.
    source: usize,
    first_left: usize,
}

fn field<'tcx>(op: &O<'tcx>, pair: Local, index: usize, ty: Ty<'tcx>) -> bool {
    matches!(op,O::Move(p) if p.local==pair &&
        matches!(p.projection.as_ref(),[PlaceElem::Field(i,t)] if i.index()==index && *t==ty))
}

fn moved(op: &O<'_>, dst: Local) -> bool {
    matches!(op,O::Move(p) if p.local==dst && p.projection.is_empty())
}

impl<'a, 'tcx> Decoder<'a, 'tcx> {
    fn set(&self, i: usize) -> Option<Set<'a, 'tcx>> {
        let p = self.path.get(i)?;
        let s = self.body[p.block].statements.get(p.statement_index)?;
        let S::Assign(pair) = &s.kind else {
            return None;
        };
        Some(Set {
            dst: pair.0.local,
            output: lowered::place_type(self.body, pair.0, true)?,
            value: &pair.1,
        })
    }

    fn test(&self, i: usize) -> Option<(&'a O<'tcx>, &'a mir::AssertMessage<'tcx>)> {
        let p = self.path.get(i)?;
        let block = &self.body[p.block];
        if p.statement_index != block.statements.len() {
            return None;
        }
        let T::Assert {
            cond,
            expected: false,
            msg,
            ..
        } = &block.terminator().kind
        else {
            return None;
        };
        Some((cond, msg))
    }

    fn ty(&self, op: &O<'tcx>) -> Option<Ty<'tcx>> {
        match op {
            O::Constant(c) => Some(c.const_.ty()),
            O::Move(p) if p.projection.is_empty() => Some(self.body.local_decls[p.local].ty),
            O::Copy(p) => lowered::place_type(self.body, *p, false),
            _ => None,
        }
    }

    // A guard local occurs only at its definition and the indicated
    // consumption(s), counting the whole body including cleanup.
    fn scratch(&self, local: Local, ty: Ty<'tcx>, count: usize) -> bool {
        let decl = &self.body.local_decls[local];
        local.index() > self.body.arg_count
            && !decl.is_user_variable()
            && decl.ty == ty
            && self.counts[local.index()] == count
    }

    fn binary(&self, i: usize, op: B) -> Option<(&'a O<'tcx>, &'a O<'tcx>)> {
        let R::BinaryOp(actual, args) = self.set(i)?.value else {
            return None;
        };
        (*actual == op).then_some((&args.0, &args.1))
    }

    fn number(&self, op: &O<'tcx>, ty: Ty<'tcx>, bits: u128) -> Option<()> {
        let O::Constant(c) = op else { return None };
        let size = self
            .tcx
            .layout_of(ty::TypingEnv::fully_monomorphized().as_query_input(ty))
            .ok()?
            .size;
        (c.const_.ty() == ty && c.const_.try_to_bits(size)? == bits).then_some(())
    }

    fn equal(&self, i: usize, operand: &O<'tcx>, bits: u128) -> Option<Local> {
        let (a, k) = self.binary(i, B::Eq)?;
        let dst = self.set(i)?.dst;
        if *a != operand.to_copy() || !self.scratch(dst, self.tcx.types.bool, 2) {
            return None;
        }
        self.number(k, self.ty(operand)?, bits)?;
        Some(dst)
    }

    fn width(&self, t: Ty<'tcx>) -> Option<u64> {
        if !t.is_integral() {
            return None;
        }
        Some(
            self.tcx
                .layout_of(ty::TypingEnv::fully_monomorphized().as_query_input(t))
                .ok()?
                .size
                .bits(),
        )
    }

    // An overflow pair copies its inputs. The assertion records the
    // original operands. Only a compound target can be a named Copy.
    fn original(&self, arg: &O<'_>) -> bool {
        match arg {
            O::Copy(p) | O::Move(p) => {
                let named = self.body.local_decls[p.local].is_user_variable()
                    || (1..=self.body.arg_count).contains(&p.local.index());
                named == matches!(arg, O::Copy(_))
            }
            O::Constant(_) => true,
            _ => false,
        }
    }

    fn overflow(
        &self,
        test: &O<'tcx>,
        op: B,
        left: &O<'tcx>,
        right: &O<'tcx>,
    ) -> Option<Group<'tcx>> {
        let operator = match op {
            B::Add => Op::Add,
            B::Sub => Op::Sub,
            B::Mul => Op::Mul,
            _ => return None,
        };
        let (a, b) = self.binary(0, op.wrapping_to_overflowing()?)?;
        let t = self.ty(left)?;
        if !self.checks
            || !self.original(left)
            || !self.original(right)
            || !t.is_integral()
            || t != self.ty(right)?
            || *a != left.to_copy()
            || *b != right.to_copy()
        {
            return None;
        }
        let pair = self.set(0)?.dst;
        let boolean = self.tcx.types.bool;
        let ty = Ty::new_tup(self.tcx, &[t, boolean]);
        let R::Use(value) = self.set(2)?.value else {
            return None;
        };
        if !self.scratch(pair, ty, 3) || !field(test, pair, 1, boolean) || !field(value, pair, 0, t)
        {
            return None;
        }
        Some(Group {
            len: 3,
            operator,
            input: t,
            result: t,
            source: 0,
            first_left: 0,
        })
    }

    fn negation(&self, test: &O<'tcx>, arg: &O<'tcx>) -> Option<Group<'tcx>> {
        let R::UnaryOp(UnOp::Neg, operand) = self.set(2)?.value else {
            return None;
        };
        let t = self.ty(operand)?;
        if !self.checks || !t.is_signed() || *arg != operand.to_copy() {
            return None;
        }
        let minimum = 1u128 << (self.width(t)? - 1);
        if !moved(test, self.equal(0, operand, minimum)?) {
            return None;
        }
        Some(Group {
            len: 3,
            operator: Op::Neg,
            input: t,
            result: t,
            source: 2,
            first_left: 0,
        })
    }

    fn quotient(&self, test: &O<'tcx>, op: B, numerator: &O<'tcx>) -> Option<Group<'tcx>> {
        let t = self.ty(numerator)?;
        let width = self.width(t)?;
        let last = if t.is_signed() { 6 } else { 2 };
        let (a, b) = self.binary(last, op)?;
        if *numerator != a.to_copy() || self.ty(b)? != t || !moved(test, self.equal(0, b, 0)?) {
            return None;
        }
        if t.is_signed() {
            let minus_one = u128::MAX >> (128 - width);
            let right = self.equal(2, b, minus_one)?;
            let left = self.equal(3, a, 1u128 << (width - 1))?;
            let (r, l) = self.binary(4, B::BitAnd)?;
            let both = self.set(4)?.dst;
            let (cond, A::Overflow(code, x, y)) = self.test(5)? else {
                return None;
            };
            if !moved(r, right)
                || !moved(l, left)
                || !self.scratch(both, self.tcx.types.bool, 2)
                || !moved(cond, both)
                || *code != op
                || *x != a.to_copy()
                || *y != b.to_copy()
            {
                return None;
            }
        }
        let operator = if op == B::Div { Op::Div } else { Op::Rem };
        Some(Group {
            len: last + 1,
            operator,
            input: t,
            result: t,
            source: last,
            first_left: if t.is_signed() { 3 } else { last },
        })
    }

    fn group(&self, first: Set<'a, 'tcx>) -> Option<Group<'tcx>> {
        if let Some((cond, msg)) = self.test(1) {
            return match msg {
                A::Overflow(op, x, y) => self.overflow(cond, *op, x, y),
                A::OverflowNeg(x) => self.negation(cond, x),
                A::DivisionByZero(a) => self.quotient(cond, B::Div, a),
                A::RemainderByZero(a) => self.quotient(cond, B::Rem, a),
                _ => None,
            };
        }
        self.direct(first.value, false)
    }

    fn direct(&self, value: &R<'tcx>, promoted: bool) -> Option<Group<'tcx>> {
        let checks = self.checks && !promoted;
        let boolean = self.tcx.types.bool;
        let (operator, input, result) = match value {
            R::UnaryOp(UnOp::Not, v) if self.ty(v)? == boolean => (Op::Not, boolean, boolean),
            R::UnaryOp(UnOp::Neg, v) => {
                let t = self.ty(v)?;
                if !(t.is_floating_point() || (t.is_integral() && t.is_signed() && !checks)) {
                    return None;
                }
                (Op::Neg, t, t)
            }
            R::BinaryOp(code, args) => {
                let t = self.ty(&args.0)?;
                let numeric = t.is_floating_point() || t.is_integral();
                if t != self.ty(&args.1)? || !(numeric || t == boolean || t == self.tcx.types.char)
                {
                    return None;
                }
                let direct = t.is_floating_point() || (t.is_integral() && !checks);
                let (op, result) = match code {
                    B::AddWithOverflow if promoted && t.is_integral() => (Op::Add, t),
                    B::SubWithOverflow if promoted && t.is_integral() => (Op::Sub, t),
                    B::MulWithOverflow if promoted && t.is_integral() => (Op::Mul, t),
                    B::Add if direct => (Op::Add, t),
                    B::Sub if direct => (Op::Sub, t),
                    B::Mul if direct => (Op::Mul, t),
                    B::Div if t.is_floating_point() || promoted && numeric => (Op::Div, t),
                    B::Rem if t.is_floating_point() || promoted && numeric => (Op::Rem, t),
                    B::Eq => (Op::Eq, boolean),
                    B::Ne => (Op::Ne, boolean),
                    B::Lt => (Op::Lt, boolean),
                    B::Le => (Op::Le, boolean),
                    B::Gt => (Op::Gt, boolean),
                    B::Ge => (Op::Ge, boolean),
                    _ => return None,
                };
                (op, t, result)
            }
            _ => return None,
        };
        Some(Group {
            len: 1,
            operator,
            input,
            result,
            source: 0,
            first_left: 0,
        })
    }
}

// Include every statement and terminator so even a non-arithmetic
// instruction breaks adjacency. All success edges have been checked.
pub(super) fn read<'tcx, 'a>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    normal: &[usize],
    counts: &[usize],
    file: &super::File,
    promotions: impl Iterator<Item = &'a promoted::Promotion>,
    visits: &super::Paths<Vec<usize>>,
    bounds: lowered::bounds::Bounds,
) -> Check<Program> {
    let mut plan = Program {
        bounds,
        ..Program::default()
    };
    let path: Vec<_> = normal
        .iter()
        .flat_map(|&n| {
            let block = mir::BasicBlock::from_usize(n);
            (0..=body[block].statements.len()).map(move |statement_index| Location {
                block,
                statement_index,
            })
        })
        .collect();
    // The same two inputs as Builder::new for a function body.
    // Constant and static bodies are outside this reader.
    let owner = tcx.local_def_id_to_hir_id(body.source.def_id().expect_local());
    let checks = tcx.sess.overflow_checks()
        || rustc_hir::find_attr!(tcx.hir_attrs(owner), RustcInheritOverflowChecks);
    let mut d = Decoder {
        tcx,
        checks,
        body,
        counts,
        path: &path,
    };
    let checks = promoted::diagnostics(&d, file, promotions)?;
    lowered::same_visits(body, visits, checks.iter().map(|(&a, &b)| (a, b)))?;
    while let Some(&point) = d.path.first() {
        if checks.contains_key(&point) || plan.bounds.support.contains(&point) {
            plan.steps.insert(point, Step::Diagnostic);
            d.path = &d.path[1..];
            continue;
        }
        let at = body.source_info(point).span;
        let invalid = (UnsupportedValue, at);
        if let Some(first) = d.set(0) {
            match first.value {
                R::UnaryOp(..) | R::BinaryOp(..) => {
                    let g = d.group(first).ok_or(invalid)?;
                    let last = d.set(g.len - 1).ok_or(invalid)?;
                    if last.output != g.result {
                        return Err(invalid);
                    }
                    let last_point = d.path[g.len - 1];
                    for &p in &d.path[..g.len - 1] {
                        plan.steps.insert(p, Step::Diagnostic);
                    }
                    plan.steps.insert(
                        last_point,
                        Step::Compute {
                            source: d.path[g.source],
                            first_left: d.path[g.first_left],
                            operator: g.operator,
                            kind: lowered::scalar(tcx, g.input).ok_or(invalid)?,
                            result: lowered::scalar(tcx, g.result).ok_or(invalid)?,
                        },
                    );
                    d.path = &d.path[g.len..];
                    continue;
                }
                R::Use(O::Move(p)) if !p.projection.is_empty() => return Err(invalid),
                _ => {}
            }
        } else if d.test(0).is_some() {
            return Err(invalid);
        }
        d.path = &d.path[1..];
    }
    Ok(plan)
}
