//! Read a standard format operation backwards from its consumer.
//! Every producer must feed the operand just read, in evaluation
//! order. No fixed local or basic block number has a meaning.
mod comparison;
mod inputs;
use super::{Format, Sink};
use crate::steps::arithmetic::promoted::{Address as Origin, Promotion};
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
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
    pub producers: Vec<Location>,
    pub(in crate::steps) borrow: Location,
    storage: InputStorage,
}

enum InputStorage {
    Private,
    Owner { drops: bool },
    Element,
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

pub(crate) enum Use {
    Formatting {
        pack: Option<Pack>,
        arguments: Local,
    },
    Comparison {
        tuple: Local,
        fields: [Local; 2],
        operation: Location,
        reborrows: Option<[Local; 2]>,
    },
}

pub(crate) struct Expansion {
    pub site: Site,
    pub path: Site,
    pub definition: String,
    pub result: Kind,
    pub to: Local,
    pub addresses: Vec<Address>,
    pub usage: Use,
    pub format: super::Consumer,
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
    pub promotions: BTreeMap<Local, Promotion>,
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
    definitions: &'a inputs::Definitions,
    macro_results: &'a BTreeMap<Location, Site>,
    span: Span,
    tokens: Tokens,
    ctx: SyntaxContext,
    private: BTreeSet<Local>,
    temporaries: BTreeMap<Local, Temporary>,
    promoted: BTreeMap<Local, (Location, Location, Origin)>,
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
        self.definition(dest, loc)
    }
    fn definition(&mut self, dest: Local, loc: Location) -> Option<&'a R<'tcx>> {
        let (l, r) = assigned(self.body, loc)?;
        if l != dest {
            return None;
        }
        self.define(dest)?;
        Some(r)
    }
    fn address(&mut self, dest: Local) -> Option<mir::Place<'tcx>> {
        let loc = self.pop()?;
        self.address_at(dest, loc)
    }
    fn address_at(&mut self, dest: Local, loc: Location) -> Option<mir::Place<'tcx>> {
        let R::Ref(_, mir::BorrowKind::Shared, place) = self.definition(dest, loc)? else {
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

    // Both standard macros collect an ordered tuple of shared
    // addresses. A format supplies written spans on the generated
    // borrows. A comparison needs the two argument spans separately.
    fn addresses(
        &mut self,
        tuple: Local,
        expected: usize,
        sites: Option<&[Span]>,
    ) -> Option<Vec<(usize, Address)>> {
        if sites.is_some_and(|s| s.len() != expected) {
            return None;
        }
        let R::Aggregate(kind, fields) = self.set(tuple)? else {
            return None;
        };
        let ty::Tuple(parts) = self.ty(tuple).kind() else {
            return None;
        };
        if !matches!(**kind, mir::AggregateKind::Tuple)
            || fields.len() != parts.len()
            || fields.len() != expected
        {
            return None;
        }
        let mut inputs = vec![];
        let mut before_call = false;
        for (i, (val, ty)) in fields.iter().zip(parts.iter()).enumerate().rev() {
            let local = moved(val)?;
            // The aggregate names its input. Find the definition
            // of that particular address. Leave all operations
            // between fields for the ordinary instruction walk.
            let (position, loc) = self.definitions.single(local)?;
            if position >= self.before.len() || self.body.source_info(loc).span.ctxt() != self.ctx {
                return None;
            }
            let place = self.address_at(local, loc)?;
            let source = place.local;
            let storage = self.storage_for(place, local)?;
            if !self.same(ty, self.ty(local)) {
                return None;
            }
            let address = if let Some(sites) = sites {
                sites[i]
            } else {
                self.body.source_info(loc).span
            };
            if self.body.local_decls[source].is_user_variable()
                || (1..=self.body.arg_count).contains(&source.index())
            {
                if place.as_local().is_none() {
                    return None;
                }
                let token = if sites.is_some() {
                    self.file.token(address, true).ok()?
                } else {
                    self.file.original_site(address)?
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
                continue;
            }
            let promotion = self.definitions.single(source).filter(|&(at, load)| {
                at < position && matches!(storage, InputStorage::Element)
                    && matches!(assigned(self.body, load), Some((dst, R::Use(O::Constant(_)))) if dst == source)
            });
            let (token, producers) = if let Some((_, load)) = promotion {
                // Demand the whole promoted body at that load.
                if !self.private.insert(source)
                    || self
                        .promoted
                        .insert(
                            source,
                            (
                                load,
                                loc,
                                if sites.is_some() {
                                    Origin::Comparison(address)
                                } else {
                                    Origin::Formatting
                                },
                            ),
                        )
                        .is_some()
                {
                    return None;
                }
                (self.file.original_site(address)?, None)
            } else {
                let (s, producers) = self.input(source, address, &storage)?;
                (s, Some(producers))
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
            if let Some(producers) = producers {
                if source == mir::RETURN_PLACE
                    || self
                        .temporaries
                        .insert(
                            source,
                            Temporary {
                                producers,
                                borrow: loc,
                                storage,
                            },
                        )
                        .is_some()
                {
                    return None;
                }
            }
            before_call = true;
        }
        inputs.reverse();
        Some(inputs)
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
        let expected = seen.iter().map(|(i, _)| *i).collect::<BTreeSet<_>>().len();
        let inputs = self.addresses(tuple, expected, None)?;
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
    fn package(
        &mut self,
        inv: Invocation,
        args: Local,
    ) -> Option<(Vec<(usize, Address)>, Option<Pack>, Format)> {
        let (&loc, rest) = self.before.split_last()?;
        self.before = rest;
        let f = function(self.body, loc)?;
        self.ctx = inv.arguments(self.tcx, f.span).ok()?;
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

    fn delivery(&self, inv: Invocation, output: Local, at: Location) -> Option<(Local, Kind)> {
        let t = self.ty(output);
        if self.body.source_info(at).span.ctxt().outer_expn() != inv.emitter {
            return None;
        }
        let kind = lowered::classify(self.tcx, self.file, t, inv.span).ok()?;
        let to = match inv.sink {
            Sink::String if kind == Kind::Value(Ground::String) => {
                let f = function(self.body, at)?;
                let [one] = *f.args else { return None };
                if !inv.consume(self.tcx, f.def, true)
                    || f.span.ctxt().outer_expn() != inv.emitter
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
        inv: Invocation,
        output: &Function<'_, 'tcx>,
        sink: Location,
        deliver: Location,
    ) -> Option<(Expansion, Vec<usize>)> {
        let [packed] = *output.args else { return None };
        if !output.params.is_empty()
            || output.span.ctxt().outer_expn() != inv.emitter
            || self.body.local_decls[output.dest].is_user_variable()
            || self.body.local_decls[output.dest]
                .source_info
                .span
                .ctxt()
                .outer_expn()
                != inv.emitter
            || !self.private.insert(output.dest)
        {
            return None;
        }
        let (inputs, pack, mut format) = self.package(inv, moved(packed)?)?;
        let (to, result) = self.delivery(inv, output.dest, deliver)?;
        format.inlined = self.tokens.inlined(
            self.file,
            inputs.iter().map(|(_, a)| {
                (
                    a.token,
                    self.temporaries.contains_key(&a.source)
                        || self.promoted.contains_key(&a.source),
                )
            }),
        )?;
        let (issues, addresses) = inputs.into_iter().unzip();
        let site = self.file.written(inv.span).ok()?;
        let expansion = Expansion {
            site,
            path: self.tokens.path,
            definition: self.tcx.def_path_str(inv.definition),
            result,
            to,
            addresses,
            usage: Use::Formatting {
                pack,
                arguments: moved(packed)?,
            },
            format: super::Consumer::Print(format),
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
        assertions: &lowered::assertions::Checks,
        bounds: &lowered::bounds::Bounds,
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
        let mut definitions = None;
        for (i, &sink) in ops.iter().enumerate() {
            let at = b.source_info(sink).span;
            if !at.from_expansion() {
                continue;
            }
            let test = assertions
                .tests
                .get(&sink.block)
                .filter(|_| b.terminator_loc(sink.block) == sink);
            let (print, tokens, span) = if let Some(test) = test {
                (None, Tokens::envelope(file, test.span)?, test.span)
            } else {
                let Some(f) = function(b, sink) else { continue };
                let Ok(inv) = Invocation::read(tcx, at) else {
                    continue;
                };
                if !inv.consume(tcx, f.def, false) {
                    continue;
                }
                (Some((inv, f)), Tokens::read(file, inv)?, inv.span)
            };
            if !bangs.remove(&tokens.bang) {
                return Err((Expansion, at));
            }
            let mut reader = Reader {
                tcx,
                file,
                body: b,
                before: &ops[..i],
                definitions: definitions.get_or_insert_with(|| inputs::Definitions::read(b, &ops)),
                macro_results: &macro_results,
                span,
                tokens,
                ctx: at.ctxt(),
                private: BTreeSet::new(),
                temporaries: BTreeMap::new(),
                promoted: BTreeMap::new(),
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
            let (expansion, issues) = if let Some((inv, f)) = print {
                reader.read(inv, &f, sink, finish)
            } else {
                reader.compare(*test.ok_or((Call, at))?, sink, finish)
            }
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
            for (source, (load, address, origin)) in reader.promoted {
                let p = Promotion::read(tcx, file, facts, load, address, source, origin)
                    .ok_or((UnsupportedValue, b.source_info(load).span))?;
                if program.promotions.insert(source, p).is_some()
                    || program.steps.insert(load, (index, Role::Private)).is_some()
                {
                    return Err((UnsupportedOperand, at));
                }
            }
            program.bindings.extend(reader.bindings);
            program.results.insert(expansion.to);
            // From the tuple through delivery all instructions
            // belong to the invocation. Before the tuple claim
            // exactly the recovered addresses, in field order.
            if test.is_some() {
                while let Some(&loc) = ops.get(end + 1) {
                    if loc != b.terminator_loc(loc.block)
                        || !matches!(b[loc.block].terminator().kind, T::Drop { .. })
                        || b.source_info(loc).span.ctxt() != at.ctxt()
                    {
                        break;
                    }
                    end += 1;
                }
            }
            // The private suffix begins with the tuple construction.
            // Only the exact addresses, and any separately checked
            // constant loads, belong to this package before that.
            let start = reader.before.len();
            let mut first = 0;
            for (n, pos) in issues.into_iter().enumerate() {
                if pos < first
                    || pos >= start
                    || program
                        .steps
                        .insert(ops[pos], (index, Role::Address(n)))
                        .is_some()
                {
                    return Err((Call, at));
                }
                first = pos + 1;
            }
            for &loc in &ops[start..=end] {
                let role = if loc == sink {
                    Role::Consume
                } else if loc == expansion.deliver {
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
                    && b.source_info(exit).span.ctxt().outer_expn() == at.ctxt().outer_expn()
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
        let temps = lowered::temporaries::Program::read(
            tcx,
            file,
            facts,
            &path,
            &mut program,
            vectors,
            &assertions.boolean,
        )?;
        if !program.calls.is_empty() {
            let other = vectors
                .support
                .union(&temps.support)
                .chain(&bounds.support)
                .chain(&assertions.boolean.support)
                .copied()
                .collect();
            program.storage(tcx, file, b, &path, &other)?;
        }
        program.bindings.extend(assertions.private.iter().copied());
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

    fn storage<'tcx>(
        &mut self,
        tcx: TyCtxt<'tcx>,
        file: &File,
        b: &Body<'tcx>,
        path: &[Location],
        other_storage: &BTreeSet<Location>,
    ) -> Check<()> {
        use mir::visit::Visitor;
        if self.calls.iter().any(|op| {
            self.private.contains_key(&op.to)
                || op.addresses.iter().any(|input| {
                    self.private.contains_key(&input.source)
                        && !self.promotions.contains_key(&input.source)
                })
        }) {
            return Err((Name, b.span));
        }
        let owned = |l: &Local| self.private.contains_key(l) || self.temporaries.contains_key(l);
        let mut promoted = BTreeSet::new();
        let mut uses = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut live = BTreeSet::new();
        // &x can occupy a private slot even after a forwarded
        // argument dies on return. The scope of that slot can
        // end in the expansion after the consumer. Index the
        // written calls whose results it has actually consumed.
        // Each expansion consumes its written inputs in order.
        // Within one expansion the ranges are disjoint. A later
        // StorageDead must belong to this very expansion and lie
        // inside exactly one consumed input, including its end.
        let mut consumed = HashMap::<SyntaxContext, Vec<Site>>::new();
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
                            if self.promotions.contains_key(&l) {
                                return Err((UnsupportedStatement, at));
                            }
                            let valid = if matches!(s.kind, S::StorageLive(_)) {
                                seen.insert(l) && live.insert(l)
                            } else {
                                live.remove(&l)
                            };
                            if !valid {
                                return Err((UnsupportedStatement, at));
                            }
                            if let Some(&id) = self.private.get(&l) {
                                let role = if self.calls[id].deliver == loc {
                                    if !pending.is_empty() {
                                        return Err((UnsupportedValue, at));
                                    }
                                    Role::Deliver
                                } else {
                                    Role::Private
                                };
                                if self.steps.insert(loc, (id, role)).is_some() {
                                    return Err((UnsupportedStatement, at));
                                }
                            }
                        }
                        if matches!(s.kind, S::StorageDead(_))
                            && self
                                .temporaries
                                .get(&l)
                                .is_some_and(|t| t.whole() && !t.drops())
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
                        // A match scrutinee can live through the print. Its
                        // comparison and every use stay ordinary instructions.
                        if !(d.ty.is_ref() || lowered::scalar(tcx, d.ty).is_some())
                            || d.is_user_variable()
                            || l.index() <= b.arg_count
                            || site.from_expansion()
                            || !file.original_site(site).is_some_and(|s| {
                                consumed.get(&at.ctxt()).is_some_and(|fields| {
                                    let n = fields.partition_point(|field| field.end <= s.start);
                                    fields.get(n).is_some_and(|field| {
                                        field.start <= s.start && s.end <= field.end
                                    })
                                })
                            })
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
                        || !self.temporaries.get(&l).is_some_and(|t| t.drops())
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
                        if value.whole() {
                            pending.push((a.source, i, at.ctxt()));
                        }
                        let fields = consumed.entry(at.ctxt()).or_default();
                        if !live.contains(&a.source)
                            || fields.last().is_some_and(|s| s.end > a.token.start)
                        {
                            return Err((UnsupportedOperand, at));
                        }
                        fields.push(a.token);
                    }
                }
            }
            for l in &visits.0 {
                if let Some(value) = self.temporaries.get(l) {
                    if !live.contains(l)
                        || !(loc == value.borrow || value.producers.contains(&loc))
                        || !uses.insert((*l, loc))
                    {
                        return Err((UnsupportedOperand, at));
                    }
                }
                if let Some(i) = self.private.get(l) {
                    let available = match self.promotions.get(l) {
                        Some(p) => {
                            (loc == p.load || loc == p.address) && promoted.insert((*l, loc))
                        }
                        None => live.contains(l),
                    };
                    if !available || self.steps.get(&loc).map(|v| &v.0) != Some(i) {
                        return Err((UnsupportedOperand, at));
                    }
                }
            }
        }
        if !live.is_empty()
            || promoted.len() != 2 * self.promotions.len()
            || seen.len() + self.promotions.len() != self.private.len() + self.temporaries.len()
            || uses.len()
                != self
                    .temporaries
                    .values()
                    .map(|t| t.producers.len() + 1)
                    .sum::<usize>()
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
                    if place.as_local().is_some_and(|l| self.temporaries.get(&l).is_some_and(|t|t.drops())))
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
