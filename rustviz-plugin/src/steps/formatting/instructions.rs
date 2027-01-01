//! Read a standard format operation backwards from its consumer.
//! Every producer must feed the operand just read, in evaluation
//! order. No fixed local or basic block number has a meaning.
use super::{Format, Sink};
use crate::steps::lowered::invocation::{constructor, Invocation, Tokens};
use crate::steps::vectors::instructions::Program as Vectors;
use crate::steps::{lowered, words::Ground, Check, File, Kind, Reason::*, Site};
use rustc_hir::def_id::DefId;
use rustc_middle::{
    mir::{
        self, Body, Local, Location, Operand as O, PlaceElem as P, Rvalue as R, StatementKind as S,
        TerminatorKind as T,
    },
    ty::{self, Ty, TyCtxt},
};
use rustc_span::{sym, Span, SyntaxContext};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Private,
    Address(usize),
    Consume,
    EndTemporary(Local),
    Deliver,
    Leave,
}

pub(crate) struct Address {
    pub source: Local,
    pub token: Site,
    pub local: Local,
    /// An intervening call can contain a statement break. This
    /// loan must already be visible while its arguments run.
    pub before_call: bool,
}

/// The producer remains an ordinary instruction.
/// Its unnamed destination is lent once to this format operation.
pub(crate) struct Temporary {
    pub producer: Location,
    borrow: Location,
    pub whole: bool,
    pub dropped: bool,
}

pub(crate) struct Pack {
    pub tuple: Local,
    pub array: Local,
    pub borrow: Location,
    pub references: [Local; 2],
    pub template: [Local; 2],
    /// Reborrowed field and resulting Argument, in array order.
    pub makers: Vec<(Local, Local)>,
}

pub(crate) struct Expansion {
    pub site: Site,
    pub path: Site,
    pub definition: String,
    pub result: Kind,
    pub to: Local,
    pub addresses: Vec<Address>,
    pub pack: Option<Pack>,
    pub arguments: Local,
    pub format: Format,
    pub sink: Location,
    pub deliver: Location,
    pub output: Local,
}

#[derive(Default)]
pub(crate) struct Program {
    pub steps: BTreeMap<Location, (usize, Role)>,
    pub calls: Vec<Expansion>,
    pub private: BTreeMap<Local, usize>,
    pub temporaries: BTreeMap<Local, Temporary>,
    pub bindings: BTreeSet<Local>,
    pub results: BTreeSet<Local>,
    pub support: BTreeSet<Location>,
}

struct Function<'a, 'tcx> {
    def: DefId,
    params: ty::GenericArgsRef<'tcx>,
    span: Span,
    dest: Local,
    args: Vec<&'a O<'tcx>>,
}

fn function<'a, 'tcx>(b: &'a Body<'tcx>, loc: Location) -> Option<Function<'a, 'tcx>> {
    if b.terminator_loc(loc.block) != loc {
        return None;
    }
    let T::Call {
        func: O::Constant(f),
        args,
        destination,
        call_source: mir::CallSource::Normal,
        target: Some(_),
        ..
    } = &b[loc.block].terminator().kind
    else {
        return None;
    };
    let ty::FnDef(def, params) = *f.const_.ty().kind() else {
        return None;
    };
    if !destination.projection.is_empty() {
        return None;
    }
    Some(Function {
        def,
        params,
        span: f.span,
        dest: destination.local,
        args: args.iter().map(|a| &a.node).collect(),
    })
}

fn moved(o: &O<'_>) -> Option<Local> {
    match o {
        O::Move(p) if p.projection.is_empty() => Some(p.local),
        _ => None,
    }
}

fn pointee<'tcx>(t: Ty<'tcx>) -> Option<Ty<'tcx>> {
    match *t.kind() {
        ty::Ref(_, t, mir::Mutability::Not) => Some(t),
        _ => None,
    }
}

fn assigned<'a, 'tcx>(b: &'a Body<'tcx>, loc: Location) -> Option<(Local, &'a R<'tcx>)> {
    let s = b[loc.block].statements.get(loc.statement_index)?;
    let S::Assign(a) = &s.kind else { return None };
    a.0.projection.is_empty().then_some((a.0.local, &a.1))
}

struct Reader<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    file: &'a File,
    body: &'a Body<'tcx>,
    before: &'a [Location],
    macro_results: &'a BTreeMap<Location, Site>,
    inv: Invocation,
    tokens: Tokens,
    ctx: SyntaxContext,
    private: BTreeSet<Local>,
    temporaries: BTreeMap<Local, Temporary>,
    bindings: BTreeSet<Local>,
}

impl<'a, 'tcx> Reader<'a, 'tcx> {
    fn ty(&self, l: Local) -> Ty<'tcx> {
        self.body.local_decls[l].ty
    }
    fn same(&self, t: Ty<'tcx>, u: Ty<'tcx>) -> bool {
        self.tcx.erase_and_anonymize_regions(t) == self.tcx.erase_and_anonymize_regions(u)
    }
    fn record_ty(&self, t: Ty<'tcx>) -> bool {
        matches!(t.kind(),ty::Adt(d,_) if Some(d.did())==self.tcx.lang_items().format_argument())
    }
    fn pop(&mut self) -> Option<Location> {
        let (&loc, rest) = self.before.split_last()?;
        self.before = rest;
        (self.body.source_info(loc).span.ctxt() == self.ctx).then_some(loc)
    }
    fn define(&mut self, l: Local) -> Option<()> {
        let decl = &self.body.local_decls[l];
        (l.index() > self.body.arg_count
            && decl.source_info.span.ctxt() == self.ctx
            && decl.is_user_variable() == self.bindings.contains(&l)
            && self.private.insert(l))
        .then_some(())
    }
    fn set(&mut self, dest: Local) -> Option<&'a R<'tcx>> {
        let loc = self.pop()?;
        let (l, r) = assigned(self.body, loc)?;
        if l != dest {
            return None;
        }
        self.define(dest)?;
        Some(r)
    }
    fn address(&mut self, dest: Local) -> Option<mir::Place<'tcx>> {
        let R::Ref(_, mir::BorrowKind::Shared, place) = self.set(dest)? else {
            return None;
        };
        Some(*place)
    }
    fn reborrow(&mut self, dest: Local) -> Option<Local> {
        let p = self.address(dest)?;
        (matches!(p.projection.as_ref(), [P::Deref]) && self.same(self.ty(dest), self.ty(p.local)))
            .then_some(p.local)
    }
    fn inspected(&mut self, expected: Option<Local>) -> Option<Local> {
        let loc = self.pop()?;
        let S::FakeRead(pair) = &self.body[loc.block]
            .statements
            .get(loc.statement_index)?
            .kind
        else {
            return None;
        };
        let (mir::FakeReadCause::ForLet(None), place) = **pair else {
            return None;
        };
        let l = place.local;
        if !place.projection.is_empty()
            || expected.is_some_and(|dest| dest != l)
            || !self.bindings.insert(l)
        {
            return None;
        }
        Some(l)
    }

    // Check a single field use against its constructor. A count has
    // no type argument. Its field must already contain &usize.
    fn record(&mut self, dest: Local) -> Option<(Local, Local, super::Record)> {
        let loc = self.pop()?;
        let f = function(self.body, loc)?;
        let op = constructor(self.tcx, f.def, true)?;
        if f.dest != dest || !self.record_ty(self.ty(dest)) || f.span.ctxt() != self.ctx {
            return None;
        }
        self.define(dest)?;
        let [arg] = *f.args else { return None };
        let l = moved(arg)?;
        let input = pointee(self.ty(l))?;
        let p = self.address(l)?;
        let [P::Field(i, field), P::Deref] = p.projection.as_ref() else {
            return None;
        };
        if !self.same(self.ty(l), *field) || f.params.first()?.as_region().is_none() {
            return None;
        }
        if op == sym::from_usize {
            if f.params.len() != 1 || input != self.tcx.types.usize {
                return None;
            }
        } else if f.params.len() != 2 || !self.same(f.params[1].as_type()?, input) {
            return None;
        }
        let ty::Tuple(types) = self.ty(p.local).kind() else {
            return None;
        };
        let index = i.index();
        if !self.same(*field, *types.get(index)?) {
            return None;
        }
        let entry = self
            .tokens
            .record(self.file, index, op, self.body.source_info(loc).span)
            .ok()?;
        Some((p.local, l, entry))
    }

    fn group(
        &mut self,
        f: &Function<'_, 'tcx>,
        shape: &mut Format,
    ) -> Option<(Vec<(usize, Address)>, Pack)> {
        let [template, records] = *f.args else {
            return None;
        };
        if f.params.len() != 3 {
            return None;
        }
        let bytes = f.params[1].as_const()?.try_to_target_usize(self.tcx)?;
        let n = f.params[2].as_const()?.try_to_target_usize(self.tcx)?;
        let borrow = self.reborrow(moved(records)?)?;
        let at = *self.before.last()?;
        let array = self.address(borrow)?.as_local()?;
        if !self.same(pointee(self.ty(borrow))?, self.ty(array)) {
            return None;
        }
        let lit = self.reborrow(moved(template)?)?;
        let R::Use(O::Constant(c)) = self.set(lit)? else {
            return None;
        };
        let ty::Array(byte, len) = *pointee(c.const_.ty())?.kind() else {
            return None;
        };
        if byte != self.tcx.types.u8
            || len.try_to_target_usize(self.tcx)? != bytes
            || !self.same(c.const_.ty(), self.ty(lit))
        {
            return None;
        }
        shape.bytes = usize::try_from(bytes).ok()?;
        self.inspected(Some(array))?;
        let R::Aggregate(kind, members) = self.set(array)? else {
            return None;
        };
        let mir::AggregateKind::Array(ty) = **kind else {
            return None;
        };
        let ty::Array(elem, len) = *self.ty(array).kind() else {
            return None;
        };
        if !self.record_ty(ty)
            || !self.record_ty(elem)
            || len.try_to_target_usize(self.tcx)? != n
            || members.len() as u64 != n
            || n == 0
        {
            return None;
        }
        let mut tuple = None;
        let mut seen = BTreeSet::new();
        let mut makers = vec![];
        for member in members.iter().rev() {
            let record = moved(member)?;
            let (t, field, maker) = self.record(record)?;
            makers.push((field, record));
            if tuple.replace(t).is_some_and(|other| other != t)
                || !seen.insert((maker.argument, maker.constructor.clone()))
            {
                return None;
            }
            shape.records.push(maker);
        }
        shape.records.reverse();
        makers.reverse();
        let tuple = self.inspected(Some(tuple?))?;
        let R::Aggregate(kind, fields) = self.set(tuple)? else {
            return None;
        };
        let ty::Tuple(parts) = self.ty(tuple).kind() else {
            return None;
        };
        if !matches!(**kind, mir::AggregateKind::Tuple)
            || fields.len() != parts.len()
            || seen.iter().map(|(i, _)| *i).collect::<BTreeSet<_>>().len() != fields.len()
        {
            return None;
        }
        let mut inputs = vec![];
        let mut before_call = false;
        for (i, (val, ty)) in fields.iter().zip(parts.iter()).enumerate().rev() {
            let local = moved(val)?;
            let loc = *self.before.last()?;
            let source = self.address(local)?.as_local()?;
            let position = self.before.len();
            let kind =
                lowered::classify(self.tcx, self.file, self.ty(source), self.inv.span).ok()?;
            if !self.same(ty, self.ty(local))
                || !self.same(pointee(self.ty(local))?, self.ty(source))
            {
                return None;
            }
            let address = self.body.source_info(loc).span;
            if self.body.local_decls[source].is_user_variable()
                || (1..=self.body.arg_count).contains(&source.index())
            {
                let token = self.file.original_site(address)?;
                inputs.push((
                    position,
                    Address {
                        local,
                        source,
                        token,
                        before_call,
                    },
                ));
                continue;
            }
            // The last producer must supply this exact place.
            // Candidate drops of moved inputs are still checked
            // by replay. No retained event can intervene.
            let producer = *self.before.iter().rev().find(|&&op| {
                op != self.body.terminator_loc(op.block)
                    || !matches!(
                        self.body[op.block].terminator().kind,
                        T::Drop { replace: false, .. }
                    )
            })?;
            let block = &self.body[producer.block];
            let dest = match block
                .statements
                .get(producer.statement_index)
                .map(|s| &s.kind)
            {
                Some(S::Assign(a))
                    if matches!(
                        a.1,
                        R::UnaryOp(..) | R::BinaryOp(..) | R::Use(O::Move(_)) | R::Aggregate(..)
                    ) =>
                {
                    a.0.as_local()?
                }
                None => match &block.terminator().kind {
                    T::Call {
                        destination,
                        target: Some(_),
                        ..
                    } => destination.as_local()?,
                    _ => return None,
                },
                _ => return None,
            };
            let span = self.body.source_info(producer).span;
            // For vec! the format address uses coordinates inside
            // alloc. Only the producer supplies the invocation id.
            if span.lo() != address.lo() || span.hi() != address.hi() {
                return None;
            }
            let token = if let Some(&invocation) = self.macro_results.get(&producer) {
                invocation
            } else {
                if span.from_expansion() {
                    return None;
                }
                self.file.original_site(span)?
            };
            inputs.push((
                position,
                Address {
                    local,
                    source,
                    token,
                    before_call,
                },
            ));
            if source == mir::RETURN_PLACE
                || kind.is_reference()
                || dest != source
                || self
                    .temporaries
                    .insert(
                        source,
                        Temporary {
                            producer,
                            borrow: loc,
                            whole: kind.marked_result(),
                            dropped: kind.needs_drop(),
                        },
                    )
                    .is_some()
            {
                return None;
            }
            before_call = true;
            if i != 0 {
                // Leave the ordinary evaluation to the main walk.
                // The previous field must have exactly the generated
                // address we encounter next in reverse order.
                while let Some((&op, rest)) = self.before.split_last() {
                    if self.body.source_info(op).span.ctxt() == self.ctx {
                        break;
                    }
                    self.before = rest;
                }
            }
        }
        inputs.reverse();
        Some((
            inputs,
            Pack {
                tuple,
                array,
                borrow: at,
                references: [borrow, moved(records)?],
                template: [lit, moved(template)?],
                makers,
            },
        ))
    }
    fn package(&mut self, args: Local) -> Option<(Vec<(usize, Address)>, Option<Pack>, Format)> {
        let (&loc, rest) = self.before.split_last()?;
        self.before = rest;
        let f = function(self.body, loc)?;
        self.ctx = self.inv.arguments(self.tcx, f.span).ok()?;
        let ty::Adt(adt, _) = *self.ty(args).kind() else {
            return None;
        };
        let pack = self.ctx.outer_expn_data().call_site.ctxt();
        if Some(adt.did()) != self.tcx.lang_items().format_arguments()
            || f.dest != args
            || f.params.first()?.as_region().is_none()
            || self.body.local_decls[args].source_info.span.ctxt() != pack
            || self.body.local_decls[args].is_user_variable()
            || !self.private.insert(args)
        {
            return None;
        }
        let mut shape = Format {
            template: self.tokens.template,
            records: vec![],
            inlined: vec![],
            bytes: 0,
        };
        let c = self.body.source_info(loc).span.ctxt();
        match constructor(self.tcx, f.def, false)? {
            name @ (sym::from_str | sym::from_str_nonconst)
                if c == pack
                    && f.params.len() == 1
                    && (name == sym::from_str) == self.tokens.empty() =>
            {
                let [O::Constant(lit)] = *f.args else {
                    return None;
                };
                let mir::Const::Val(mir::ConstValue::Slice { meta, .. }, ty) = lit.const_ else {
                    return None;
                };
                if !pointee(ty)?.is_str() {
                    return None;
                }
                shape.bytes = usize::try_from(meta).ok()?;
                Some((vec![], None, shape))
            }
            sym::new if c == self.ctx => {
                let (addresses, group) = self.group(&f, &mut shape)?;
                Some((addresses, Some(group), shape))
            }
            _ => None,
        }
    }

    fn delivery(&self, output: Local, at: Location) -> Option<(Local, Kind)> {
        let t = self.ty(output);
        if self.body.source_info(at).span.ctxt().outer_expn() != self.inv.emitter {
            return None;
        }
        let kind = lowered::classify(self.tcx, self.file, t, self.inv.span).ok()?;
        let to = match self.inv.sink {
            Sink::String if kind == Kind::Value(Ground::String) => {
                let f = function(self.body, at)?;
                let [one] = *f.args else { return None };
                if !self.inv.consume(self.tcx, f.def, true)
                    || f.span.ctxt().outer_expn() != self.inv.emitter
                    || moved(one)? != output
                    || f.params.len() != 1
                    || f.params[0].as_type()? != t
                {
                    return None;
                }
                f.dest
            }
            Sink::Out | Sink::Error if kind == Kind::Value(Ground::Unit) => {
                let (dest, value) = assigned(self.body, at)?;
                match value {
                    R::Use(O::Constant(lit)) if lit.const_.ty().is_unit() => {}
                    R::Aggregate(k, a)
                        if matches!(**k, mir::AggregateKind::Tuple) && a.is_empty() => {}
                    _ => return None,
                }
                dest
            }
            _ => return None,
        };
        (self.ty(to) == t).then_some((to, kind))
    }

    fn read(
        &mut self,
        output: &Function<'_, 'tcx>,
        sink: Location,
        deliver: Location,
    ) -> Option<(Expansion, Vec<usize>)> {
        let [packed] = *output.args else { return None };
        if !output.params.is_empty()
            || output.span.ctxt().outer_expn() != self.inv.emitter
            || self.body.local_decls[output.dest].is_user_variable()
            || self.body.local_decls[output.dest]
                .source_info
                .span
                .ctxt()
                .outer_expn()
                != self.inv.emitter
            || !self.private.insert(output.dest)
        {
            return None;
        }
        let (inputs, pack, mut format) = self.package(moved(packed)?)?;
        let (to, result) = self.delivery(output.dest, deliver)?;
        format.inlined = self.tokens.inlined(
            self.file,
            inputs
                .iter()
                .map(|(_, a)| (a.token, self.temporaries.contains_key(&a.source))),
        )?;
        let (issues, addresses) = inputs.into_iter().unzip();
        let site = self.file.written(self.inv.span).ok()?;
        let expansion = Expansion {
            site,
            path: self.tokens.path,
            definition: self.tcx.def_path_str(self.inv.definition),
            result,
            to,
            addresses,
            pack,
            arguments: moved(packed)?,
            format,
            sink,
            deliver,
            output: output.dest,
        };
        Some((expansion, issues))
    }
}

impl Program {
    pub(in crate::steps) fn read<'tcx>(
        tcx: TyCtxt<'tcx>,
        file: &File,
        facts: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
        normal: &[usize],
        bangs: &mut BTreeSet<rustc_span::BytePos>,
        vectors: &Vectors,
    ) -> Check<(Self, lowered::temporaries::Program)> {
        let b = &facts.body;
        let mut program = Self::default();
        let mut macro_results: BTreeMap<_, _> = vectors
            .calls
            .iter()
            .map(|(&loc, v)| (loc, v.site))
            .collect();
        let mut ops = vec![];
        let mut path = vec![];
        for &number in normal {
            let bb = mir::BasicBlock::from_usize(number);
            for (i, s) in b[bb].statements.iter().enumerate() {
                let loc = Location {
                    block: bb,
                    statement_index: i,
                };
                path.push(loc);
                if !matches!(s.kind, S::StorageLive(_) | S::StorageDead(_)) {
                    ops.push(loc);
                }
            }
            let end = b.terminator_loc(bb);
            ops.push(end);
            path.push(end);
        }
        for (i, &sink) in ops.iter().enumerate() {
            let at = b.source_info(sink).span;
            if !at.from_expansion() {
                continue;
            }
            let Some(f) = function(b, sink) else { continue };
            let Ok(inv) = Invocation::read(tcx, at) else {
                continue;
            };
            if !inv.consume(tcx, f.def, false) {
                continue;
            }
            let tokens = Tokens::read(file, inv)?;
            if !bangs.remove(&tokens.bang) {
                return Err((Expansion, at));
            }
            let mut reader = Reader {
                tcx,
                file,
                body: b,
                before: &ops[..i],
                macro_results: &macro_results,
                inv,
                tokens,
                ctx: at.ctxt(),
                private: BTreeSet::new(),
                temporaries: BTreeMap::new(),
                bindings: BTreeSet::new(),
            };
            // A block can destroy arguments in between. Claim each
            // such terminator below, in storage order, or reject it.
            let mut end = i + 1;
            while ops.get(end).is_some_and(|&loc| {
                loc == b.terminator_loc(loc.block)
                    && matches!(b[loc.block].terminator().kind, T::Drop { .. })
            }) {
                end += 1;
            }
            let &finish = ops.get(end).ok_or((Call, at))?;
            let (expansion, issues) = reader
                .read(&f, sink, finish)
                .ok_or((UnsupportedValue, at))?;
            let index = program.calls.len();
            for l in reader.private {
                if program.private.insert(l, index).is_some() {
                    return Err((Name, at));
                }
            }
            for (l, value) in reader.temporaries {
                if program.temporaries.insert(l, value).is_some() {
                    return Err((Name, at));
                }
            }
            program.bindings.extend(reader.bindings);
            program.results.insert(expansion.to);
            // From the tuple through delivery all instructions
            // belong to the invocation. Before the tuple claim
            // exactly the recovered addresses, in field order.
            let mut start = reader.before.len();
            for (n, pos) in issues.into_iter().enumerate() {
                if pos < start
                    || pos >= i
                    || program
                        .steps
                        .insert(ops[pos], (index, Role::Address(n)))
                        .is_some()
                {
                    return Err((Call, at));
                }
                start = pos + 1;
            }
            for &loc in &ops[start..=end] {
                let role = if loc == sink {
                    Role::Consume
                } else if loc == finish {
                    Role::Deliver
                } else {
                    Role::Private
                };
                if program.steps.insert(loc, (index, role)).is_some() {
                    return Err((Call, at));
                }
            }
            if expansion.result == Kind::STRING
                && macro_results.insert(finish, expansion.site).is_some()
            {
                return Err((Call, at));
            }
            // With no written braces, the Goto out of a match arm
            // can carry the span of the macro's own closing brace.
            // It must directly follow delivery in this invocation,
            // apart from storage, and have exactly the sink's visits.
            if let Some(&exit) = ops.get(end + 1) {
                if exit == b.terminator_loc(exit.block)
                    && matches!(b[exit.block].terminator().kind, T::Goto { .. })
                    && b.source_info(exit).span.ctxt().outer_expn() == inv.emitter
                {
                    let next = if finish == b.terminator_loc(finish.block) {
                        let T::Call {
                            target: Some(to), ..
                        } = b[finish.block].terminator().kind
                        else {
                            return Err((Call, at));
                        };
                        to
                    } else {
                        finish.block
                    };
                    if next != exit.block
                        || program.steps.insert(exit, (index, Role::Leave)).is_some()
                    {
                        return Err((Call, at));
                    }
                }
            }
            program.calls.push(expansion);
        }
        let temps =
            lowered::temporaries::Program::read(tcx, file, facts, &path, &mut program, vectors)?;
        if !program.calls.is_empty() {
            let other = vectors.support.union(&temps.support).copied().collect();
            program.storage(b, &path, &other)?;
        }
        Ok((program, temps))
    }
}

// An unobserved use could keep an address alive or send it to
// another call. Check every occurrence, including cleanup.
#[derive(Default)]
struct Touches(Vec<Local>);
impl<'tcx> mir::visit::Visitor<'tcx> for Touches {
    fn visit_local(&mut self, l: Local, _: mir::visit::PlaceContext, _: Location) {
        self.0.push(l);
    }
}

impl Program {
    pub(in crate::steps) fn parts(&self) -> impl Iterator<Item = (Location, Location)> + '_ {
        self.steps
            .iter()
            .map(|(&at, &(index, _))| (at, self.calls[index].sink))
    }

    fn storage(
        &mut self,
        b: &Body<'_>,
        path: &[Location],
        other_storage: &BTreeSet<Location>,
    ) -> Check<()> {
        use mir::visit::Visitor;
        if self.calls.iter().any(|op| {
            self.private.contains_key(&op.to)
                || op
                    .addresses
                    .iter()
                    .any(|input| self.private.contains_key(&input.source))
        }) {
            return Err((Name, b.span));
        }
        let owned = |l: &Local| self.private.contains_key(l) || self.temporaries.contains_key(l);
        let mut uses = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut live = BTreeSet::new();
        // &x can occupy a private slot even after a forwarded
        // argument dies on return. The scope of that slot can
        // end in the expansion after the consumer. Index the
        // written calls whose results it has actually consumed.
        let mut consumed = BTreeMap::<_, (Span, SyntaxContext)>::new();
        let mut visits = Touches::default();
        // Every anonymous whole needs a unique end after this sink.
        // Numbers leave no public storage, even when interspersed.
        let mut pending = vec![];
        for &loc in path {
            let at = b.source_info(loc).span;
            visits.0.clear();
            let bb = &b[loc.block];
            let role = self.steps.get(&loc).copied();
            if matches!(role, Some((_, Role::Deliver))) && !pending.is_empty() {
                return Err((UnsupportedValue, at));
            }
            if let Some(s) = bb.statements.get(loc.statement_index) {
                match s.kind {
                    S::StorageLive(l) | S::StorageDead(l)
                        if owned(&l) || self.results.contains(&l) =>
                    {
                        if owned(&l) {
                            let valid = if matches!(s.kind, S::StorageLive(_)) {
                                seen.insert(l) && live.insert(l)
                            } else {
                                live.remove(&l)
                            };
                            if !valid {
                                return Err((UnsupportedStatement, at));
                            }
                            if let Some(&id) = self.private.get(&l) {
                                if self.steps.insert(loc, (id, Role::Private)).is_some() {
                                    return Err((UnsupportedStatement, at));
                                }
                            }
                        }
                        if matches!(s.kind, S::StorageDead(_))
                            && self
                                .temporaries
                                .get(&l)
                                .is_some_and(|t| t.whole && !t.dropped)
                        {
                            let Some((expected, i, ctx)) = pending.pop() else {
                                return Err((UnsupportedStatement, at));
                            };
                            if expected != l
                                || at.ctxt() != ctx
                                || self.steps.insert(loc, (i, Role::EndTemporary(l))).is_some()
                            {
                                return Err((UnsupportedStatement, at));
                            }
                        }
                        self.support.insert(loc);
                        continue;
                    }
                    S::StorageDead(l)
                        if at.from_expansion()
                            && !at.is_desugaring(rustc_span::DesugaringKind::RangeExpr)
                            && !other_storage.contains(&loc) =>
                    {
                        let d = &b.local_decls[l];
                        let site = d.source_info.span;
                        if !d.ty.is_ref()
                            || d.is_user_variable()
                            || l.index() <= b.arg_count
                            || site.from_expansion()
                            || !consumed.range(..=site.lo()).next_back().is_some_and(
                                |(_, &(call, context))| call.contains(site) && at.ctxt() == context,
                            )
                        {
                            return Err((Expansion, at));
                        }
                        self.support.insert(loc);
                    }
                    _ => visits.visit_statement(s, loc),
                }
            } else {
                if let (
                    Some((i, Role::Private)),
                    T::Drop {
                        place,
                        replace: false,
                        ..
                    },
                ) = (role, &bb.terminator().kind)
                {
                    let l = place.as_local().ok_or((Projection, at))?;
                    if !live.contains(&l)
                        || !self.temporaries.get(&l).is_some_and(|t| t.dropped)
                        || pending.pop() != Some((l, i, at.ctxt()))
                    {
                        return Err((UnsupportedValue, at));
                    }
                    self.steps.insert(loc, (i, Role::EndTemporary(l)));
                    continue;
                }
                visits.visit_terminator(bb.terminator(), loc);
                if matches!(bb.terminator().kind,T::Drop{place,..} if self.results.contains(&place.local))
                {
                    self.support.insert(loc);
                }
            }
            if let Some(&(i, Role::Consume)) = self.steps.get(&loc) {
                for a in &self.calls[i].addresses {
                    if let Some(value) = self.temporaries.get(&a.source) {
                        if value.whole {
                            pending.push((a.source, i, at.ctxt()));
                        }
                        let site = b.source_info(value.producer).span.source_callsite();
                        if !live.contains(&a.source)
                            || consumed.insert(site.lo(), (site, at.ctxt())).is_some()
                        {
                            return Err((UnsupportedOperand, at));
                        }
                    }
                }
            }
            for l in &visits.0 {
                if let Some(value) = self.temporaries.get(l) {
                    if !live.contains(l)
                        || !(loc == value.producer || loc == value.borrow)
                        || !uses.insert((*l, loc))
                    {
                        return Err((UnsupportedOperand, at));
                    }
                }
                if let Some(i) = self.private.get(l) {
                    if !live.contains(l) || self.steps.get(&loc).map(|v| &v.0) != Some(i) {
                        return Err((UnsupportedOperand, at));
                    }
                }
            }
        }
        if !live.is_empty()
            || seen.len() != self.private.len() + self.temporaries.len()
            || uses.len() != 2 * self.temporaries.len()
        {
            return Err((UnsupportedStatement, b.span));
        }
        for (block, bb) in b
            .basic_blocks
            .iter_enumerated()
            .filter(|(_, bb)| bb.is_cleanup)
        {
            visits.0.clear();
            for (i, s) in bb.statements.iter().enumerate() {
                visits.visit_statement(
                    s,
                    Location {
                        block,
                        statement_index: i,
                    },
                );
            }
            if visits.0.iter().any(owned) {
                return Err((Cleanup, bb.terminator().source_info.span));
            }
            let loc = b.terminator_loc(block);
            visits.0.clear();
            visits.visit_terminator(bb.terminator(), loc);
            if visits.0.iter().any(|l| self.temporaries.contains_key(l))
                && !matches!(bb.terminator().kind,T::Drop{place,replace:false,..}
                    if place.as_local().is_some_and(|l| self.temporaries.get(&l).is_some_and(|t|t.dropped)))
            {
                return Err((Cleanup, bb.terminator().source_info.span));
            }
            if let T::Drop { place, .. } = bb.terminator().kind {
                if let Some(&i) = self.private.get(&place.local) {
                    let op = &self.calls[i];
                    if op.result != Kind::Value(Ground::String)
                        || op.output != place.local
                        || !place.projection.is_empty()
                    {
                        return Err((Cleanup, bb.terminator().source_info.span));
                    }
                    self.support.insert(loc);
                }
                if self.results.contains(&place.local)
                    || self.temporaries.contains_key(&place.local)
                {
                    self.support.insert(loc);
                }
            }
        }
        // Generated debug roots for the two super lets. Their spelling
        // is deliberately irrelevant, even with a parameter named args.
        let mut remaining = self.bindings.clone();
        for info in &b.var_debug_info {
            if let mir::VarDebugInfoContents::Place(p) = info.value {
                if owned(&p.local)
                    && (!p.projection.is_empty()
                        || info.composite.is_some()
                        || info.source_info.span.ctxt()
                            != b.local_decls[p.local].source_info.span.ctxt()
                        || !remaining.remove(&p.local))
                {
                    return Err((Pattern, info.source_info.span));
                }
            }
        }
        if !remaining.is_empty() {
            return Err((Pattern, b.span));
        }
        Ok(())
    }
}
