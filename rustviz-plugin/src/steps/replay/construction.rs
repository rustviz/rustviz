//! Match ordinary MIR aggregate stores to their written boundaries.
//! Syntax gives dates and labels. The actual variant and operand
//! positions, modes, types and producers come from instructions.
use super::*;
use rustc_hir::{self as hir, ExprKind as E};
use rustc_middle::ty;
use rustc_span::{BytePos, Symbol};
use std::collections::HashMap;

struct Argument {
    site: Site,
    label: Option<(Symbol, Site)>,
    immediate_row: usize,
}

pub(super) struct SiteOfBuild {
    pub site: Site,
    finish: usize,
    head: Site,
    // Node carrying an annotation and whether it is a callable ctor.
    named: Option<(hir::HirId, bool)>,
    inputs: Vec<Argument>,
    // For an installing tuple the assignment may supply either span.
    direct: Option<(Target, Site, Site)>,
}

// Between the initial run of '(' and final run of ')', the least
// parenthesis depth is the number of pairs enclosing the entire
// expression. E.g. ((A)(x)) reaches depth one between A and x.
// A tuple needs one of those pairs for its own list of positions.
pub(super) fn without_groups(file: &File, e: &hir::Expr<'_>) -> Check<Span> {
    let span = e.span;
    site(file, span)?;
    inner_span(file, span, matches!(e.kind, E::Tup(_)))
}

pub(super) fn inner_span(file: &File, span: Span, tuple: bool) -> Check<Span> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
    let text = file
        .original_site(span)
        .and_then(|s| file.original_text(s))
        .ok_or(Error::Source)?;
    if !text.starts_with('(') {
        return Ok(span);
    }
    let mut at = span.lo();
    let mut tokens = vec![];
    for t in tokenize(text, FrontmatterAllowed::No) {
        let start = at;
        at = at + BytePos(t.len);
        if !matches!(
            t.kind,
            K::Whitespace | K::LineComment { .. } | K::BlockComment { .. }
        ) {
            tokens.push((t.kind, start, at));
        }
    }
    let left = tokens.iter().take_while(|t| t.0 == K::OpenParen).count();
    let right = tokens
        .iter()
        .rev()
        .take_while(|t| t.0 == K::CloseParen)
        .count();
    let (mut depth, mut least) = (left, left);
    for t in &tokens[left..tokens.len() - right] {
        match t.0 {
            K::OpenParen => depth += 1,
            K::CloseParen => depth = depth.checked_sub(1).ok_or(Error::Source)?,
            _ => (),
        }
        least = least.min(depth);
    }
    if depth != right {
        return Err(Error::Source);
    }
    if tuple {
        least = least.checked_sub(1).ok_or(Error::Source)?;
    }
    let body = &tokens[least..tokens.len() - least];
    let lo = body.first().ok_or(Error::Source)?.1;
    let hi = body.last().ok_or(Error::Source)?.2;
    Ok(span.with_lo(lo).with_hi(hi))
}

fn argument(file: &File, a: &hir::Expr<'_>, label: Option<(Symbol, Site)>) -> Check<Argument> {
    let expr = site(file, a.span.source_callsite())?;
    let immediate_row = match a.kind {
        E::Lit(_)
        | E::Unary(
            _,
            hir::Expr {
                kind: E::Lit(_), ..
            },
        ) => token(file, a.span, false)?.first,
        E::Tup([]) => site(file, without_groups(file, a)?)?.first,
        E::Block(..) | E::Assign(..) | E::AssignOp(..) if !a.span.from_expansion() => {
            site(file, without_groups(file, a)?)?.last
        }
        _ => expr.last,
    };
    Ok(Argument {
        site: expr,
        label,
        immediate_row,
    })
}

pub(super) fn vector<'tcx>(
    file: &File,
    b: &Body<'tcx>,
    types: &ty::TypeckResults<'tcx>,
    e: &'tcx hir::Expr<'tcx>,
    op: &crate::steps::vectors::instructions::Creation,
) -> Check<(SiteOfBuild, &'tcx [hir::Expr<'tcx>])> {
    use crate::steps::vectors::instructions::Arm;
    let outer = site(file, e.span.source_callsite())?;
    if outer != op.site || e.span.ctxt().outer_expn() != op.invocation.id {
        return Err(Error::Operand);
    }
    let E::Call(f, args) = e.kind else {
        return Err(Error::Operand);
    };
    let check = |node: &hir::Expr<'_>, index: ty::UserTypeAnnotationIndex| {
        let a = b.user_type_annotations.get(index).ok_or(Error::Operand)?;
        if node.span != a.span || types.user_provided_types().get(node.hir_id) != Some(&*a.user_ty)
        {
            return Err(Error::Operand);
        }
        Ok(())
    };
    let inputs = match (&op.arm, args) {
        (Arm::Empty(annotation), []) => {
            check(f, *annotation)?;
            args
        }
        (Arm::Repeat { .. }, [_, _]) => args,
        (Arm::List { allocation, .. }, [write]) => {
            let E::Call(_, [make, array]) = write.kind else {
                return Err(Error::Operand);
            };
            let E::Call(allocator, []) = make.kind else {
                return Err(Error::Operand);
            };
            check(allocator, *allocation)?;
            let E::Array(items) = array.kind else {
                return Err(Error::Operand);
            };
            items
        }
        _ => return Err(Error::Operand),
    };
    Ok((
        SiteOfBuild {
            site: outer,
            finish: outer.last,
            head: op.path,
            named: None,
            inputs: inputs
                .iter()
                .map(|a| argument(file, a, None))
                .collect::<Check<_>>()?,
            direct: None,
        },
        inputs,
    ))
}

pub(super) fn locate(
    file: &File,
    e: &hir::Expr<'_>,
    direct: Option<(Target, Site, Site)>,
) -> Check<SiteOfBuild> {
    let outer = site(file, e.span)?;
    let own = without_groups(file, e)?;
    let finish = site(file, own)?.last;
    let positional = |args: &[hir::Expr<'_>]| {
        args.iter()
            .map(|a| argument(file, a, None))
            .collect::<Check<Vec<_>>>()
    };
    let (head, named, inputs) = match e.kind {
        E::Tup(args) => (
            site(file, own.with_hi(own.lo() + BytePos(1)))?,
            None,
            positional(args)?,
        ),
        E::Call(
            f @ hir::Expr {
                kind: E::Path(ref q),
                ..
            },
            args,
        ) => (
            site(file, q.span())?,
            Some((f.hir_id, true)),
            positional(args)?,
        ),
        E::Path(ref q) => (site(file, q.span())?, Some((e.hir_id, false)), vec![]),
        E::Struct(q, fields, _) => {
            let inputs = fields
                .iter()
                .map(|f| {
                    argument(
                        file,
                        f.expr,
                        Some((f.ident.name, site(file, f.ident.span)?)),
                    )
                })
                .collect::<Check<_>>()?;
            (site(file, q.span())?, Some((e.hir_id, false)), inputs)
        }
        _ => return Err(Error::Source),
    };
    Ok(SiteOfBuild {
        site: outer,
        finish,
        head,
        named,
        inputs,
        direct,
    })
}

impl<'tcx> Machine<'_, 'tcx> {
    pub(super) fn constant(&self, c: &mir::ConstOperand<'tcx>) -> Check<Option<Immediate>> {
        let ty = c.const_.ty();
        // A string literal can pass through a temporary and a shared
        // reborrow, even in the same list as a direct slice constant.
        if let mir::Const::Val(value @ mir::ConstValue::Slice { .. }, _) = c.const_ {
            if !matches!(ty.kind(), ty::Ref(_, text, m) if text.is_str() && !m.is_mut())
                || c.user_ty.is_some()
            {
                return Err(Error::Operand);
            }
            let bytes = value
                .try_get_slice_bytes_for_diagnostics(self.tcx)
                .ok_or(Error::Operand)?;
            let text = std::str::from_utf8(bytes).map_err(|_| Error::Operand)?;
            return Ok(Some(Immediate::String {
                site: site(self.file, c.span)?,
                text: text.to_owned(),
                row: token(self.file, c.span, false)?.first,
            }));
        }
        if ty.is_ref() {
            return Ok(None);
        }
        if c.user_ty.is_some() {
            return Err(Error::Operand);
        }
        let value =
            if ty.is_unit() && matches!(c.const_, mir::Const::Val(mir::ConstValue::ZeroSized, _)) {
                Literal::ImplicitUnit
            } else {
                let int = c.const_.try_to_scalar_int().ok_or(Error::Operand)?;
                let bits = int.to_bits(int.size());
                let ty = lowered::classify(self.tcx, self.file, ty, c.span)
                    .map_err(|_| Error::Operand)?;
                Literal::Scalar {
                    ty,
                    bits: format!("{bits:x}"),
                }
            };
        Ok(Some(Immediate::Ground(Constant {
            site: site(self.file, c.span)?,
            value,
        })))
    }

    fn shape(
        &self,
        syntax: &SiteOfBuild,
        kind: &mir::AggregateKind<'tcx>,
        ty: ty::Ty<'tcx>,
    ) -> Check<(Shape, HashMap<Symbol, usize>)> {
        let mut labels = HashMap::new();
        let constructor = match (kind, *ty.kind(), syntax.named) {
            (&mir::AggregateKind::Tuple, ty::Tuple(_), None) => Constructor::Tuple,
            (
                &mir::AggregateKind::Adt(id, index, args, annotation, None),
                ty::Adt(d, params),
                Some((node, call)),
            ) if d.did() == id
                && self.tcx.erase_and_anonymize_regions(params)
                    == self.tcx.erase_and_anonymize_regions(args) =>
            {
                let variant = d.variants().get(index).ok_or(Error::Operand)?;
                // For a tuple constructor rustc changes TypeOf to the
                // enclosing ADT when replacing the HIR call by an ADT.
                let types = self.tcx.typeck(node.owner.def_id);
                let mut expected = types.user_provided_types().get(node).copied();
                if call {
                    if let Some(u) = &mut expected {
                        if let ty::UserTypeKind::TypeOf(def, _) = &mut u.value.kind {
                            *def = id;
                        }
                    }
                }
                let observed = annotation
                    .map(|i| {
                        self.body
                            .user_type_annotations
                            .get(i)
                            .map(|a| *a.user_ty)
                            .ok_or(Error::Operand)
                    })
                    .transpose()?;
                if observed != expected {
                    return Err(Error::Operand);
                }
                for (i, field) in variant.fields.iter_enumerated() {
                    if labels.insert(field.name, i.index()).is_some() {
                        return Err(Error::Operand);
                    }
                }
                if d.is_enum() {
                    Constructor::Variant {
                        index: index.index(),
                        name: lowered::types::spelling(self.tcx, variant.def_id, variant.name),
                    }
                } else {
                    Constructor::Struct
                }
            }
            _ => return Err(Error::Operand),
        };
        Ok((
            Shape {
                head: syntax.head,
                constructor,
            },
            labels,
        ))
    }

    // A bare Self naming a unit struct is lowered as a zero-sized
    // constant, not as an ordinary aggregate store. Check both the
    // impl's exact self type and the original zero-field occurrence.
    pub(super) fn unit_constructor(
        &mut self,
        dst: Local,
        c: &mir::ConstOperand<'tcx>,
    ) -> Check<Value> {
        let syntax = self.outline.builds.pop_front().ok_or(Error::Source)?;
        let Some((node, false)) = syntax.named else {
            return Err(Error::Operand);
        };
        let hir::Node::Expr(e) = self.tcx.hir_node(node) else {
            return Err(Error::Source);
        };
        let E::Path(ref path) = e.kind else {
            return Err(Error::Operand);
        };
        let ty = self.body.local_decls[dst].ty;
        let hir::def::Res::SelfCtor(parent) =
            self.tcx.typeck(node.owner.def_id).qpath_res(path, node)
        else {
            return Err(Error::Operand);
        };
        if !syntax.inputs.is_empty()
            || syntax.direct.is_some()
            || parent != self.tcx.local_parent(node.owner.def_id).to_def_id()
            || self
                .tcx
                .type_of(parent)
                .instantiate_identity()
                .skip_norm_wip()
                != ty
            || c.const_.ty() != ty
            || c.user_ty.is_some()
            || !matches!(c.const_, mir::Const::Val(mir::ConstValue::ZeroSized, _))
            || !matches!(ty.kind(),ty::Adt(d,args) if args.is_empty() && d.is_struct() && d.non_enum_variant().fields.is_empty())
            || token(self.file, c.span, false)? != syntax.head
        {
            return Err(Error::Operand);
        }
        let site = syntax.site;
        let result =
            lowered::classify(self.tcx, self.file, ty, c.span).map_err(|_| Error::Operand)?;
        let shape = Shape {
            head: syntax.head,
            constructor: Constructor::Struct,
        };
        let id = self.record(
            site.end,
            site.last,
            Build {
                site,
                shape,
                fields: vec![],
                result,
            },
        );
        Ok(Value {
            input: Input::From(id),
            row: Some(site.last),
            constant: None,
        })
    }

    pub(super) fn assemble(
        &mut self,
        dst: mir::Place<'tcx>,
        kind: &mir::AggregateKind<'tcx>,
        args: &[Operand<'tcx>],
        span: Span,
    ) -> Check<Value> {
        let at = site(self.file, span)?;
        if args.is_empty() && matches!(kind, mir::AggregateKind::Tuple) {
            return Ok(Value {
                input: Input::Constant,
                row: None,
                constant: Some(Immediate::Ground(Constant {
                    site: at,
                    value: Literal::Unit,
                })),
            });
        }
        let syntax = self.outline.builds.pop_front().ok_or(Error::Source)?;
        let ty = lowered::place_type(self.body, dst, true).ok_or(Error::Destination)?;
        let (shape, labels) = self.shape(&syntax, kind, ty)?;
        let site = syntax.site;
        let result =
            lowered::classify(self.tcx, self.file, ty, span).map_err(|_| Error::Operand)?;
        if syntax.inputs.len() != args.len() {
            return Err(Error::Operand);
        }
        // Consume *actual* saved values once, in MIR position order.
        // Only then match written labels. Never re-read a named place.
        let values = args
            .iter()
            .map(|op| self.argument(op, span).map(Some))
            .collect::<Check<Vec<_>>>()?;
        let fields = self.contributions(syntax.inputs, labels, values)?;
        let row = if let Some((target, left, assign)) = syntax.direct {
            if self.outline.named(dst.local) != Some(target.place.slot)
                || target.through != !dst.projection.is_empty()
                || self.outline.stores.front().map(|s| s.target) != Some(target)
                || at != if result.needs_drop() { left } else { assign }
            {
                return Err(Error::Destination);
            }
            self.replace(target, site.end, site.last)?;
            site.last
        } else {
            if at != site || self.replacement.is_some() {
                return Err(Error::Order);
            }
            syntax.finish
        };
        Ok(self.product(site, row, shape, fields, result))
    }

    fn contributions(
        &self,
        inputs: Vec<Argument>,
        labels: HashMap<Symbol, usize>,
        mut values: Vec<Option<Value>>,
    ) -> Check<Vec<Contribution>> {
        if inputs.len() != values.len() {
            return Err(Error::Operand);
        }
        let mut fields = Vec::with_capacity(values.len());
        for (i, raw) in inputs.into_iter().enumerate() {
            let (index, name, label) = match raw.label {
                None => (i, None, None),
                Some((name, at)) => (
                    *labels.get(&name).ok_or(Error::Operand)?,
                    Some(self.file.original_text(at).ok_or(Error::Source)?.to_owned()),
                    Some(at),
                ),
            };
            let field = Field {
                index,
                name,
                label,
                expression: raw.site,
            };
            let saved = values
                .get_mut(index)
                .and_then(Option::take)
                .ok_or(Error::Operand)?;
            let element = match (saved.input, saved.constant) {
                (Input::From(k) | Input::Computed(k), None) => {
                    if !(raw.site.start..=raw.site.end).contains(&self.parts[k]) {
                        return Err(Error::Order);
                    }
                    Element::Produced(k)
                }
                (Input::Constant, Some(immediate)) => {
                    let value = match immediate {
                        Immediate::Ground(c) => c,
                        Immediate::String { site, text, .. } => Constant {
                            site,
                            value: Literal::Text(text),
                        },
                    };
                    if value.site.start < raw.site.start || value.site.end > raw.site.end {
                        return Err(Error::Operand);
                    }
                    let cut = self.parts.partition_point(|&point| point <= raw.site.end);
                    Element::Constant {
                        value,
                        cut,
                        row: raw.immediate_row,
                    }
                }
                _ => return Err(Error::Operand),
            };
            fields.push(Contribution { field, element });
        }
        Ok(fields)
    }

    pub(super) fn vector(
        &mut self,
        op: &crate::steps::vectors::instructions::Creation,
        args: &[rustc_span::Spanned<Operand<'tcx>>],
    ) -> Check<Value> {
        use crate::steps::vectors::instructions::Arm;
        let syntax = self.outline.builds.pop_front().ok_or(Error::Source)?;
        if syntax.site != op.site || syntax.head != op.path || self.replacement.is_some() {
            return Err(Error::Order);
        }
        let (constructor, values) = match &op.arm {
            Arm::Empty(_) => (Constructor::EmptyVector, Vec::new()),
            Arm::Repeat {
                element,
                initialization,
            } => {
                let values = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let v = self.argument(&a.node, a.span)?;
                        self.take_input(v, op.path, i).map(Some)
                    })
                    .collect::<Check<_>>()?;
                (
                    Constructor::Repeat {
                        element: element.clone(),
                        initialization: *initialization,
                    },
                    values,
                )
            }
            Arm::List { store, .. } => {
                let (at, cut, values) = self.pending_array.take().ok_or(Error::Operand)?;
                if *store != at || cut != self.events.len() {
                    return Err(Error::Order);
                }
                (Constructor::List, values)
            }
        };
        let fields = self.contributions(syntax.inputs, HashMap::new(), values)?;
        let shape = Shape {
            head: op.path,
            constructor,
        };
        Ok(self.product(op.site, op.site.last, shape, fields, op.result.clone()))
    }

    pub(super) fn product(
        &mut self,
        site: Site,
        row: usize,
        shape: Shape,
        fields: Vec<Contribution>,
        result: Kind,
    ) -> Value {
        let id = self.record(
            site.end,
            row,
            Build {
                site,
                shape,
                fields,
                result,
            },
        );
        Value {
            input: Input::From(id),
            row: Some(row),
            constant: None,
        }
    }
}
