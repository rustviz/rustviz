//! Read dates from source occurrences. The same operation can be
//! pictured here and cited in an answer much further down the page.
use super::*;
use syn::{spanned::Spanned, visit::Visit, Expr};

pub(super) mod arguments;
mod lists;
pub(super) mod printing;
pub(super) use lists::check as chosen_list_inputs;

#[derive(Default)]
pub(super) struct Ends {
    arguments: arguments::Arguments,
    outputs: Vec<(Bytes, Bytes)>,
    operations: BTreeMap<usize, usize>,
    subscripts: BTreeMap<usize, (Bytes, usize)>,
    index_of: BTreeMap<Extent, Extent>,
    entries: BTreeMap<usize, usize>,
    assignments: BTreeMap<usize, Assignment>,
    left_operands: BTreeMap<(usize, usize), usize>,
    choices: Vec<(Bytes, Vec<Bytes>, bool)>,
    bindings: BTreeMap<usize, usize>,
    initializers: BTreeMap<usize, Bytes>,
    ranges: BTreeSet<Extent>,
    constants: BTreeSet<Extent>,
    dereferences: BTreeMap<usize, Bytes>,
    macros: Vec<(Bytes, usize)>,
    printed: BTreeMap<Extent, printing::Place>,
    fields: BTreeMap<usize, Vec<(Bytes, usize)>>,
    blocks: BTreeMap<usize, usize>,
    selected: BTreeMap<Extent, Vec<lists::Input>>,
    receivers: BTreeMap<usize, (Bytes, usize)>,
    calculations: BTreeMap<(usize, usize), usize>,
    tails: BTreeMap<usize, Tail>,
}

struct Assignment {
    right: Bytes,
    end: usize,
    choice: bool,
}

// A call that is itself a block tail delivers () at the brace.
// Other result types are delivered at the call. This distinction
// is semantic even in a function whose signature we cannot see.
struct Tail {
    bytes: Bytes,
    close: usize,
    unit: std::cell::OnceCell<bool>,
}

impl Tail {
    fn unit(&self, source: &Source<'_>, prefix: usize) -> bool {
        *self.unit.get_or_init(|| {
            let mut code = source.text.to_string();
            let end = prefix + self.bytes.end;
            code.insert_str(end, "; }");
            code.insert_str(prefix + self.bytes.start, "{ let _: () = ");
            let errors = diagnostics(&code).unwrap();
            assert!(
                errors.is_empty() || errors.iter().any(|e| e["code"]["code"] == "E0308"),
                "{errors:?}"
            );
            errors.is_empty()
        })
    }
}

fn ungroup(mut e: &Expr) -> &Expr {
    while let Expr::Paren(p) = e {
        e = &p.expr;
    }
    e
}

fn operand(mut e: &Expr) -> &Expr {
    loop {
        e = match e {
            Expr::Paren(p) => &p.expr,
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => &u.expr,
            _ => return e,
        };
    }
}

// When a scalar is copied directly by a switch, rustc can put
// E0503 on the pattern. Recover just that test's named operand
// from the edited file. A nested computation has its own read.
pub(super) fn scalar_operand(text: &str, pattern: Bytes) -> Option<Bytes> {
    use syn::Pat;
    struct Test {
        pattern: Bytes,
        found: Option<Bytes>,
    }
    impl Visit<'_> for Test {
        fn visit_expr_let(&mut self, t: &syn::ExprLet) {
            if t.pat.span().byte_range() == self.pattern {
                let mut p = &*t.pat;
                while let Pat::Paren(inner) = p {
                    p = &inner.pat;
                }
                if !matches!(p, Pat::Lit(_)) {
                    return;
                }
                if let Expr::Path(path) = operand(&t.expr) {
                    if path.qself.is_none() && path.path.get_ident().is_some() {
                        assert!(self.found.replace(path.span().byte_range()).is_none());
                    }
                }
                return;
            }
            syn::visit::visit_expr_let(self, t);
        }
    }
    let file = syn::parse_file(text).ok()?;
    let prefix = file.shebang.as_deref().map_or(0, str::len);
    let mut test = Test {
        pattern: pattern.start.checked_sub(prefix)?..pattern.end.checked_sub(prefix)?,
        found: None,
    };
    test.visit_file(&file);
    test.found.map(|r| prefix + r.start..prefix + r.end)
}

fn assignment(e: &Expr) -> Option<(&Expr, &Expr)> {
    use syn::BinOp::*;
    match e {
        Expr::Assign(a) => Some((&a.left, &a.right)),
        Expr::Binary(b)
            if matches!(
                b.op,
                AddAssign(_) | SubAssign(_) | MulAssign(_) | DivAssign(_) | RemAssign(_)
            ) =>
        {
            Some((&b.left, &b.right))
        }
        _ => None,
    }
}

fn scalar(e: &Expr) -> bool {
    matches!(e, Expr::Lit(_))
        || matches!(e, Expr::Unary(u)
        if matches!(u.op, syn::UnOp::Neg(_)) && matches!(ungroup(&u.expr), Expr::Lit(_)))
}

// A constant or calculation can have just one link, the name
// being declared. Follow the initializer to its supplying tail.
// A block delivers its own unit value even after an assignment.
fn supplied(e: &Expr) -> usize {
    let mut value = ungroup(e);
    let mut close = None;
    while let Expr::Block(b) = value {
        let end = b.block.span().end().line;
        let Some(syn::Stmt::Expr(tail, None)) = b.block.stmts.last() else {
            return end;
        };
        close = Some(end);
        value = ungroup(tail);
    }
    if scalar(value) {
        if close.is_some() {
            value.span().start().line
        } else {
            e.span().end().line
        }
    } else if matches!(value, Expr::Tuple(t) if t.elems.is_empty()) {
        close.unwrap_or(e.span().end().line)
    } else if assignment(value).is_some() {
        close.unwrap_or(value.span().end().line)
    } else {
        value.span().end().line
    }
}

impl Ends {
    fn add(&mut self, token: impl Spanned, value: impl Spanned) {
        self.operations
            .insert(token.span().byte_range().start, value.span().end().line);
    }

    // The link to a field can be a literal in the tail of a block.
    // The value goes into the aggregate when the field is complete.
    fn inputs<'a>(&mut self, head: impl Spanned, e: &Expr, fields: impl Iterator<Item = &'a Expr>) {
        let at = head.span().byte_range().start;
        self.add(head, e);
        self.fields.insert(
            at,
            fields
                .map(|v| (v.span().byte_range(), ungroup(v).span().end().line))
                .collect(),
        );
    }

    fn write(&mut self, left: &Expr, right: &Expr) {
        let place = operand(left);
        self.add(place, right);
        self.assignments.insert(
            place.span().byte_range().start,
            Assignment {
                right: right.span().byte_range(),
                end: right.span().end().line,
                choice: matches!(ungroup(right), Expr::If(_) | Expr::Match(_)),
            },
        );
    }
}

impl Ends {
    fn result(&mut self, sig: &syn::Signature, body: &syn::Block) {
        if let syn::ReturnType::Type(_, ty) = &sig.output {
            let scope = sig.fn_token.span.byte_range().start..body.span().byte_range().end;
            self.outputs.push((scope, ty.span().byte_range()));
        }
    }
}

impl<'a> Visit<'a> for Ends {
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        self.result(&f.sig, &f.block);
        syn::visit::visit_item_fn(self, f);
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        self.result(&f.sig, &f.block);
        syn::visit::visit_impl_item_fn(self, f);
    }

    fn visit_block(&mut self, block: &'a syn::Block) {
        let bytes = block.span().byte_range();
        self.blocks.insert(bytes.start, bytes.end);
        syn::visit::visit_block(self, block);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        // A write includes the complete right operand. Record it
        // after visiting the dereference on the left.
        syn::visit::visit_expr(self, e);
        if let Expr::Binary(b) = e {
            // For an overloaded operation the token denotes completion.
            // && and || mark the decision before their right operand.
            if !matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) {
                self.inputs(b.op, e, [b.left.as_ref(), b.right.as_ref()].into_iter());
            }
        }
        if let Some((left, right)) = assignment(e) {
            if let Expr::Binary(b) = e {
                // A reservation cites the input and its operator.
                // The write to that place can happen much later.
                let place = operand(left).span();
                self.left_operands.insert(
                    (place.byte_range().start, b.op.span().byte_range().start),
                    place.end().line,
                );
            }
            self.write(left, right);
            return;
        }
        let inner = ungroup(e);
        // A whole call can deliver a number on another line
        // than its receiver. Look it up with both endpoints.
        if matches!(
            inner,
            Expr::Binary(_) | Expr::Unary(_) | Expr::Lit(_) | Expr::Call(_) | Expr::MethodCall(_)
        ) {
            let bytes = e.span().byte_range();
            let row = if scalar(inner) {
                inner.span().start().line
            } else {
                inner.span().end().line
            };
            self.calculations.insert((bytes.start, bytes.end), row);
        }
        match e {
            Expr::Block(b) => {
                let Some(syn::Stmt::Expr(tail, None)) = b.block.stmts.last() else {
                    return;
                };
                let call = ungroup(tail);
                let start = match call {
                    Expr::Call(c) => operand(&c.func).span(),
                    Expr::MethodCall(c) => c.method.span(),
                    Expr::Macro(m) => m.mac.path.span(),
                    _ => return,
                };
                let close = b.block.span().end().line;
                if close > call.span().end().line {
                    self.tails.insert(
                        start.byte_range().start,
                        Tail {
                            bytes: tail.span().byte_range(),
                            close,
                            unit: Default::default(),
                        },
                    );
                }
            }
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => {
                self.add(operand(e), &u.expr);
                self.dereferences.insert(
                    operand(e).span().byte_range().start,
                    u.expr.span().byte_range(),
                );
            }
            Expr::Reference(r) => {
                // A temporary can be linked as one complete borrow expression.
                let bytes = e.span().byte_range();
                self.calculations
                    .insert((bytes.start, bytes.end), e.span().end().line);
                if r.mutability.is_none() && closed(&r.expr) {
                    self.constants.insert((bytes.start, bytes.end));
                }
                // Taking the address of *p uses p without a load.
                let place = operand(&r.expr).span();
                self.operations
                    .insert(place.byte_range().start, place.start().line);
            }
            Expr::Call(c) => {
                self.arguments.call(c);
                self.inputs(operand(&c.func), e, c.args.iter());
            }
            Expr::Struct(s) => self.inputs(&s.path, e, s.fields.iter().map(|f| &f.expr)),
            Expr::Tuple(t) => self.inputs(e, e, t.elems.iter()),
            Expr::Path(_) => self.add(e, e),
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                self.choices.push((
                    b.op.span().byte_range(),
                    vec![b.right.span().byte_range(), 0..0],
                    false,
                ));
            }
            Expr::If(choice) => {
                self.add(e, e);
                let mut arms = vec![choice.then_branch.span().byte_range()];
                arms.push(
                    choice
                        .else_branch
                        .as_ref()
                        .map_or(0..0, |(_, b)| b.span().byte_range()),
                );
                self.choices
                    .push((choice.cond.span().byte_range(), arms, false));
                // A release on entry links to the arm label. On a
                // bypass the label is the if and only the test ran.
                let opening = choice.then_branch.brace_token.span.open();
                self.entries
                    .insert(opening.byte_range().start, opening.start().line);
                if let Expr::Let(test) = choice.cond.as_ref() {
                    self.entries.insert(
                        test.pat.span().byte_range().start,
                        choice.then_branch.span().start().line,
                    );
                }
                if let Some((label, body)) = &choice.else_branch {
                    self.entries
                        .insert(label.span.byte_range().start, body.span().start().line);
                } else {
                    self.entries.insert(
                        choice.if_token.span.byte_range().start,
                        choice.cond.span().end().line,
                    );
                }
            }
            Expr::Match(choice) => {
                self.add(e, e);
                self.choices.push((
                    choice.expr.span().byte_range(),
                    choice
                        .arms
                        .iter()
                        .map(|arm| arm.body.span().byte_range())
                        .collect(),
                    true,
                ));
                for arm in &choice.arms {
                    self.entries.insert(
                        arm.pat.span().byte_range().start,
                        arm.body.span().start().line,
                    );
                }
            }
            Expr::MethodCall(m) => {
                self.inputs(&m.method, e, m.args.iter());
                self.receivers.insert(
                    m.method.span().byte_range().start,
                    (
                        ungroup(&m.receiver).span().byte_range(),
                        m.span().byte_range().end,
                    ),
                );
            }
            Expr::Index(i) => {
                let delimiters = i.bracket_token.span;
                self.add(delimiters.open(), e);
                let open = delimiters.open().byte_range().start;
                let close = delimiters.close().byte_range().end;
                assert!(self
                    .subscripts
                    .insert(open, (i.expr.span().byte_range(), close))
                    .is_none());
                if matches!(ungroup(&i.index), Expr::Range(_)) {
                    self.ranges.insert(brackets(i));
                } else if let Expr::Path(base) = ungroup(&i.expr) {
                    let name = base.span().byte_range();
                    assert!(self
                        .index_of
                        .insert((name.start, name.end), brackets(i))
                        .is_none());
                }
            }
            _ => {}
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.add(&m.path, m);
        // An implicit borrow linked inside an invocation belongs
        // to the whole invocation, also for an imported macro.
        self.macros
            .push((m.span().byte_range(), m.span().end().line));
        let Some(name) = m.path.segments.last() else {
            return;
        };
        let list = name.ident == "vec";
        let borrowed = matches!(
            name.ident.to_string().as_str(),
            "print"
                | "eprint"
                | "println"
                | "eprintln"
                | "format"
                | "format_args"
                | "assert_eq"
                | "assert_ne"
        );
        // Keep the original token spans, including nested statements.
        type Arguments = syn::punctuated::Punctuated<Expr, syn::Token![,]>;
        let mut repetition = false;
        let args = if let Ok(args) = m.parse_body_with(Arguments::parse_terminated) {
            args.into_iter().collect::<Vec<_>>()
        } else if list {
            let Ok((value, count)) = m.parse_body_with(|input: syn::parse::ParseStream<'_>| {
                let value = input.parse::<Expr>()?;
                input.parse::<syn::Token![;]>()?;
                Ok((value, input.parse::<Expr>()?))
            }) else {
                return;
            };
            repetition = true;
            vec![value, count]
        } else {
            return;
        };
        if !list && !borrowed {
            // A plain assert! tests its expression by value. Visit
            // written operands at their own ends, also under an alias.
            for arg in &args {
                self.visit_expr(arg);
            }
            return;
        }
        if list {
            self.chosen(m, &args, repetition);
            self.fields.insert(
                m.path.span().byte_range().start,
                args.iter()
                    .map(|v| (v.span().byte_range(), ungroup(v).span().end().line))
                    .collect(),
            );
        }
        // Explicit formatting arguments are evaluated in written order.
        // The final run of plain names, then any captures, is borrowed
        // as part of the format operation. A preceding name is ready
        // before any following calculation, block or call starts.
        let mut finish = !list;
        for expr in args.iter().rev() {
            let value = match expr {
                Expr::Assign(a) if !list => a.right.as_ref(),
                expr => expr,
            };
            self.visit_expr(value);
            if !list {
                self.printed_input(m, value);
            }
            if finish {
                let plain = ungroup(value);
                if matches!(plain, Expr::Path(_)) {
                    self.add(plain, m);
                } else {
                    finish = false;
                }
            }
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        syn::visit::visit_local(self, l);
        let pat = match &l.pat {
            syn::Pat::Type(t) => &*t.pat,
            other => other,
        };
        if let (syn::Pat::Ident(id), Some(init)) = (pat, &l.init) {
            // A copied element ends the receiver loan at the closing
            // bracket. A reference inspection includes outer parentheses.
            let value = match ungroup(&init.expr) {
                index @ Expr::Index(_) => index,
                _ => &init.expr,
            };
            self.add(&id.ident, value);
            let start = id.ident.span().byte_range().start;
            self.bindings.insert(start, supplied(&init.expr));
            self.initializers.insert(start, value.span().byte_range());
        }
    }
}

fn index<'a>(source: &'a Source<'_>) -> &'a (usize, Ends) {
    source.ends.get_or_init(|| {
        let file = syn::parse_file(source.text).unwrap();
        let mut ends = Ends::default();
        ends.arguments.declarations(&file);
        ends.visit_file(&file);
        (file.shebang.as_deref().map_or(0, str::len), ends)
    })
}

// Read the whole result type of the function declaring this name.
// A nested function can have a different promise on the same row.
pub(super) fn result_type(source: &Source<'_>, declaration: [usize; 3]) -> Bytes {
    let (offset, syntax) = index(source);
    let at = source.bytes(declaration).start - offset;
    let (_, ty) = syntax
        .outputs
        .iter()
        .filter(|(body, _)| body.contains(&at))
        .min_by_key(|(body, _)| body.len())
        .expect("no result type for borrow");
    ty.start + offset..ty.end + offset
}

// A copied element has no continuing reference in a destination.
// Its receiver can nevertheless be borrowed across several lines.
// Recover the actual bracket pair and the base from the source.
pub(super) fn indexed_base(source: &Source<'_>, pieces: &[[usize; 3]]) -> Bytes {
    let (prefix, ends) = index(source);
    let open = source.bytes(pieces[0]).start;
    let (base, close) = &ends.subscripts[&(open - prefix)];
    let end = prefix + close;
    assert_eq!(source.bytes(*pieces.last().unwrap()).end, end);
    let mut parts = pieces.iter().map(|&p| source.bytes(p)).peekable();
    for row in pieces[0][0]..=pieces.last().unwrap()[0] {
        let start = source.physical[row - 1];
        let lo = start.max(open);
        let units = source.visible[row - 1].encode_utf16().count();
        let hi = source.bytes([row, 0, units]).end.min(end);
        if lo >= hi {
            continue;
        }
        let next = if parts.peek().is_some_and(|p| p.start < hi) {
            let piece = parts.next().unwrap();
            assert!(lo <= piece.start && piece.end == hi);
            piece.start
        } else {
            hi
        };
        assert!(
            source.text[lo..next].trim().is_empty(),
            "missing part of subscript"
        );
    }
    assert!(parts.next().is_none());
    prefix + base.start..prefix + base.end
}

// A sign can be printed below a join. Read the branch from the
// innermost body at the actual source of the value.
pub(super) fn supply(source: &Source<'_>, at: [usize; 3]) -> &'static str {
    let (prefix, ends) = index(source);
    let start = source.bytes(at).start - prefix;
    let (_, matched, arm) = ends
        .choices
        .iter()
        .flat_map(|(_, arms, matched)| {
            arms.iter()
                .enumerate()
                .map(move |(i, body)| (body, *matched, i))
        })
        .filter(|(body, ..)| body.contains(&start))
        .min_by_key(|(body, ..)| body.len())
        .expect("no branch for this supply");
    match (matched, arm) {
        (true, _) => "This arm",
        (false, 0) => "The if block",
        (false, 1) => "The else branch",
        _ => unreachable!(),
    }
}

// The fork key names a byte in the test, even when the test
// has grouping parentheses. Recover the body from the source.
pub(super) fn arm(source: &Source<'_>, test: usize, leg: usize) -> (Bytes, bool) {
    let (prefix, ends) = index(source);
    let (_, arms, matched) = ends
        .choices
        .iter()
        .filter(|(expr, ..)| expr.contains(&(test - prefix)))
        .min_by_key(|(expr, ..)| expr.len())
        .expect("leg without a choice");
    let range = &arms[leg];
    (prefix + range.start..prefix + range.end, *matched)
}

pub(super) fn end(source: &Source<'_>, at: [usize; 3]) -> usize {
    completion(source, source.bytes(at).start)
}

/// A range such as [..end] gives a view into the list. A
/// single position can supply a reference stored in the list.
type Extent = (usize, usize);

fn brackets(i: &syn::ExprIndex) -> Extent {
    (
        i.bracket_token.span.open().byte_range().start,
        i.bracket_token.span.close().byte_range().end,
    )
}

fn head(m: &syn::Macro) -> Extent {
    (
        m.path.span().byte_range().start,
        m.bang_token.span.byte_range().end,
    )
}

// Pieces are UTF-16 ranges in the original file. A path or a pair
// of brackets can have several pieces on different rows.
fn extent(source: &Source<'_>, prefix: usize, pieces: &[[usize; 3]]) -> Extent {
    let first = source.bytes(pieces[0]);
    let last = source.bytes(*pieces.last().unwrap());
    (first.start - prefix, last.end - prefix)
}

// Recognize the shape here. Rustc checks the lifetime of the
// highlighted expression below, including ambiguous paths.
fn closed(e: &Expr) -> bool {
    match ungroup(e) {
        Expr::Lit(_) => true,
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Neg(_) | syn::UnOp::Not(_)) && closed(&u.expr),
        Expr::Binary(b) => {
            !matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_))
                && closed(&b.left)
                && closed(&b.right)
        }
        Expr::Path(_) => true,
        Expr::Call(c) => matches!(ungroup(&c.func), Expr::Path(_)) && c.args.iter().all(closed),
        Expr::Tuple(t) => t.elems.iter().all(closed),
        Expr::Struct(s) => s.rest.is_none() && s.fields.iter().all(|f| closed(&f.expr)),
        _ => false,
    }
}
pub(super) fn constant_assignment(source: &Source<'_>, d: &Details, item: &Item) {
    let &[input, binding] = item.pieces.as_slice() else {
        panic!("missing address or binding")
    };
    let (prefix, ends) = index(source);
    let (a, b) = extent(source, *prefix, &d.pieces[input - 1]);
    let key = extent(source, *prefix, &d.pieces[binding - 1]).0;
    let rhs = ends
        .initializers
        .get(&key)
        .or_else(|| ends.assignments.get(&key).map(|s| &s.right))
        .expect("no receiving name");
    assert!(rhs.start <= a && b <= rhs.end);
    let mut candidates = ends
        .constants
        .range((a, 0)..(b, 0))
        .filter(|(_, end)| *end <= b);
    let &(start, end) = candidates.next().expect("missing constant expression");
    assert!(candidates.next().is_none(), "ambiguous constant expression");
    // Keep type inference from the receiving context. The function is
    // local to the callee expression so cannot shadow the operand.
    let mut code = source.text.to_owned();
    code.insert(*prefix + end, ')');
    code.insert_str(
        *prefix + start,
        "({ fn keep<T>(x: &'static T) -> &'static T { x } keep })(",
    );
    let errors = diagnostics(&code).unwrap();
    assert!(
        errors.is_empty(),
        "local address called a constant: {errors:?}"
    );
}
pub(super) fn range_key(source: &Source<'_>, key: &[[usize; 3]]) -> bool {
    let (prefix, ends) = index(source);
    ends.ranges.contains(&extent(source, *prefix, key))
}

/// Was the whole initializer this subscript? For a later
/// assignment or an arm, still check the destination occurrence.
pub(super) fn index_initializer(
    source: &Source<'_>,
    target: [usize; 3],
    owner: [usize; 3],
    close: [usize; 3],
) -> bool {
    let (prefix, ends) = index(source);
    let place = source.bytes(target).start - prefix;
    let start = source.bytes(owner).start - prefix;
    let end = source.bytes(close).end - prefix;
    let init = ends.initializers.get(&place);
    let rhs = init
        .or_else(|| ends.assignments.get(&place).map(|a| &a.right))
        .expect("subscript without a receiving position");
    assert!(
        rhs.start <= start && end <= rhs.end,
        "subscript outside its assignment"
    );
    init.is_some() && rhs.start == start && rhs.end == end
}

pub(super) fn assignment_end(source: &Source<'_>, target: [usize; 3]) -> usize {
    let (prefix, ends) = index(source);
    ends.assignments[&(source.bytes(target).start - prefix)].end
}

// A read through the named pointer in a subscript completes
// after the key, even when it contains a block of statements.
pub(super) fn read_end(source: &Source<'_>, name: &Bytes) -> usize {
    let (prefix, ends) = index(source);
    ends.index_of
        .get(&(name.start - prefix, name.end - prefix))
        .map(|&(_, close)| source.file_line(prefix + close - 1))
        .unwrap_or_else(|| completion(source, name.start))
}

pub(super) fn completion(source: &Source<'_>, byte: usize) -> usize {
    let (prefix, ends) = index(source);
    let key = byte - prefix;
    ends.operations
        .get(&key)
        .copied()
        .or_else(|| {
            ends.macros
                .iter()
                .filter(|(span, _)| span.contains(&key))
                .min_by_key(|(span, _)| span.len())
                .map(|&(_, row)| row)
        })
        .unwrap_or_else(|| source.file_line(byte))
}

// Every part of a charge to storage has the date of this
// particular close. Its other links can be much earlier.
fn close(mark: Node<'_, '_>, source: &Source<'_>, d: &Details, row: usize, at: usize) {
    let slot = d.items[at].fact["End"].as_u64().unwrap();
    assert_eq!(mark.attribute("data-rv-kind"), Some("dot"));
    let links = links(source, d, &d.items[at]);
    let brace = links[0];
    assert_eq!(source.token(brace), "}");
    assert_eq!(row, brace[0]);
    let Some(primary) = d.items.get(at + 1) else {
        return;
    };
    // A storage charge reserves a track even on one source line.
    assert_eq!(at, 0);
    assert!(!mark.has_attribute("data-rv-drop"));
    #[derive(serde::Deserialize)]
    enum Payment {
        Storage(usize, usize),
        StorageAt(u64, usize),
        StorageOn(u64, usize, u64),
        StorageAcross(u64, usize, u64, u64),
        StorageFor(u64, u64),
    }
    let read = |item: &Item| serde_json::from_value::<Payment>(item.fact.clone()).unwrap();
    if !mark.has_attribute("data-rv-ways") {
        let Payment::Storage(first, count) = read(primary) else {
            panic!("missing storage run")
        };
        assert!(count != 0 && first.checked_add(count).is_some());
        assert_eq!(d.items.len(), 2);
        return;
    }
    let all = mask(mark, "data-rv-ways");
    let (column, required) = match read(primary) {
        Payment::StorageAt(s, n) if n > 0 => (s, all),
        Payment::StorageOn(s, n, paid) if n >= paid.count_ones() as usize => (s, paid),
        Payment::StorageAcross(s, n, paid, required) => {
            assert!(paid != 0 && n >= paid.count_ones() as usize);
            assert!(paid != required && paid & !required == 0);
            (s, required)
        }
        _ => panic!("missing storage charge"),
    };
    assert_eq!(column, slot);
    assert!(required != 0 && required & !all == 0);
    let mut reasons = BTreeSet::new();
    for item in &d.items[2..] {
        let Payment::StorageFor(s, users) = read(item) else {
            panic!("an additional reason cannot charge a second run")
        };
        assert_eq!(s, slot);
        assert!(users != 0 && users != required && users & !required == 0);
        assert!(reasons.insert(users));
    }
}

// A saved input and its receipt have the same two links. Distinguish
// them in evaluation order before looking at any row or coordinate.
#[derive(Default)]
pub(super) struct Transfers {
    indirect: BTreeMap<[usize; 3], usize>,
    last: BTreeMap<([usize; 3], [usize; 3]), u64>,
    separate: BTreeSet<([usize; 3], [usize; 3])>,
}

impl Transfers {
    pub(super) fn end(&self, source: &Source<'_>, at: [usize; 3]) -> usize {
        self.indirect
            .get(&at)
            .map(|&n| source.file_line(n - 1))
            .unwrap_or_else(|| end(source, at))
    }
    pub(super) fn record(&mut self, mark: Node<'_, '_>, source: &Source<'_>, d: &Details) {
        // A star on a subscript means a direct use of the pointer.
        // An arrow lending a Vec to Index instead has its own dates.
        if mark.attribute("data-rv-kind") == Some("dot")
            && mark.children().any(|n| n.has_tag_name("path"))
        {
            let (prefix, ends) = index(source);
            for item in &d.items {
                if !item.fact["Event"].is_number() && item.fact["At"][2] != "Load" {
                    continue;
                }
                let Some((&first, rest)) = item.pieces.split_first() else {
                    continue;
                };
                let name = &d.pieces[first - 1];
                let Some(&at) = ends.index_of.get(&extent(source, *prefix, name)) else {
                    continue;
                };
                let key = rest
                    .iter()
                    .map(|&n| &d.pieces[n - 1])
                    .find(|p| extent(source, *prefix, p) == at)
                    .expect("indirect read missing its index");
                let object = indexed_base(source, key);
                assert!(object.contains(&source.bytes(name[0]).start));
                self.indirect.insert(name[0], prefix + at.1);
            }
        }
        for item in &d.items {
            let &[a, b, ..] = item.pieces.as_slice() else {
                continue;
            };
            let pair = (d.pieces[a - 1][0], d.pieces[b - 1][0]);
            if let Some(id) = item.fact["Event"].as_u64() {
                let last = self.last.entry(pair).or_default();
                *last = (*last).max(id);
            } else if item.fact["StoreAt"].is_number() {
                self.separate.insert(pair);
            }
        }
    }

    pub(super) fn check(&self, mark: Node<'_, '_>, source: &Source<'_>, d: &Details, row: usize) {
        // A plain close may follow another act on the same dot.
        // Account for the whole prefix independently.
        let stop = d.items.iter().position(|item| item.fact["End"].is_number());
        if let Some(at) = stop {
            close(mark, source, d, row, at);
        }
        let (prefix, ends) = index(source);
        let key = |at| source.bytes(at).start - prefix;
        for item in &d.items[..stop.unwrap_or(d.items.len())] {
            let links: Vec<_> = item.pieces.iter().map(|&i| &d.pieces[i - 1]).collect();
            let first = links[0];
            let at = first[0];
            let fact = &item.fact;
            let event = fact["Event"].as_u64();
            let finish = || self.end(source, at);
            let expected = if fact["At"][2] == "Complete" {
                finish()
            } else if fact["At"][2] == "Lend" {
                first.last().unwrap()[0]
            } else if event.is_some() || fact["At"].is_array() {
                let start = key(at);
                let stop = source.bytes(*first.last().unwrap()).end - prefix;
                let mut date = ends
                    .calculations
                    .get(&(start, stop))
                    .or_else(|| ends.bindings.get(&start))
                    .copied()
                    .unwrap_or_else(finish);
                if let Some(tail) = ends.tails.get(&start) {
                    if tail.unit(source, *prefix) {
                        date = tail.close;
                    }
                }
                if let [_, second, rest @ ..] = links.as_slice() {
                    let to = second[0];
                    if let Some(&input) = ends.left_operands.get(&(start, key(to))) {
                        date = input;
                    }
                    // Event numbers distinguish the two stops on a
                    // straight page. In a family the second stop has
                    // its own StoreAt. A reference supplied in
                    // an arm links the target on the arm itself.
                    // An ordinary single transfer into an assignment
                    // gives the delivery date to both ends.
                    let receipt = match event {
                        Some(id) => self.last.get(&(at, to)) == Some(&id),
                        None => !self.separate.contains(&(at, to)),
                    };
                    if receipt {
                        if let Some(write) = ends.assignments.get(&key(to)) {
                            if event.is_some() || write.right.contains(&start) && !write.choice {
                                date = write.end;
                            }
                        } else if let [close] = rest {
                            if event.is_some() && source.token(close[0]) == "}" {
                                date = close[0][0];
                            }
                        }
                    }
                }
                date
            } else if let Some(id) = fact["StoreAt"].as_u64().or_else(|| fact["Prior"].as_u64()) {
                // On a branching drawing a separate installation
                // names its destination, even if its first link goes
                // back to an earlier move on the chosen arm.
                ends.operations[&(id as usize - prefix)]
            } else if let Some(end) = fact["EndAt"].as_array() {
                let last = *first.last().unwrap();
                assert_eq!(source.bytes(last).end, end[2].as_u64().unwrap() as usize);
                last[0]
            } else if fact["TestEnd"].is_array() {
                links[1][0][0]
            } else if fact["ReleaseAt"].is_array() || fact["ReleaseOn"].is_array() {
                ends.entries.get(&key(at)).copied().unwrap_or_else(finish)
            } else if fact["Release"].is_number()
                || fact["Direct"].is_array()
                || fact["DirectAt"].is_number()
            {
                finish()
            } else if fact["Element"].is_array() {
                ends.fields[&key(links[1][0])]
                    .iter()
                    .find(|(span, _)| span.contains(&key(at)))
                    .expect("missing field")
                    .1
            } else {
                // The type accompanies its result. A paired sign follows its arrow.
                assert!(
                    fact["ResultType"].is_number() || fact["Function"].is_number(),
                    "{fact}"
                );
                continue;
            };
            assert_eq!(row, expected, "{fact} at {links:?}");
        }
    }
}

pub(super) fn number_in(text: &str) -> Option<usize> {
    [" on L", " after L", " from L"]
        .into_iter()
        .find_map(|prefix| {
            let (_, tail) = text.split_once(prefix)?;
            let n = tail.bytes().take_while(u8::is_ascii_digit).count();
            (n > 0).then(|| tail[..n].parse().unwrap())
        })
}

// A gap or an exit can cite a move without repeating its link.
// Follow the transfer in this column back to its operand.
fn moved(mark: Node<'_, '_>, source: &Source<'_>, line: usize) -> Bytes {
    let slot = mark.attribute("data-rv-var");
    let column = |kind| {
        mark.parent().unwrap().children().filter(move |n| {
            n.attribute("data-rv-kind") == Some(kind) && n.attribute("data-rv-var") == slot
        })
    };
    let shape = mark.first_element_child().unwrap();
    let y = if shape.has_tag_name("circle") {
        number(shape, "cy")
    } else {
        let point = shape
            .attribute("points")
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        point.split_once(',').unwrap().1.parse().unwrap()
    };
    let mut last = None;
    for dot in column("dot") {
        let height = number(dot.first_element_child().unwrap(), "cy");
        if height <= y {
            let d = caption(dot, source);
            for item in d.items {
                // A wildcard can mention an already moved value.
                if item.fact.get("Event").is_some() && !item.text.starts_with("This pattern ") {
                    last = last.max(Some((height, d.pieces[item.pieces[0] - 1][0])));
                }
            }
        }
    }
    let (_, at) = last.expect("missing move");
    assert_eq!(at[0], line, "move of {slot:?}");
    source.bytes(at)
}

// A same-row answer underlines the semicolon where an edit
// fits. The last operation link precedes that extra address.
pub(super) fn links(source: &Source<'_>, d: &Details, i: &Item) -> Vec<[usize; 3]> {
    let mut sites: Vec<_> = i.pieces.iter().map(|&p| d.pieces[p - 1][0]).collect();
    if i.fact["Gap"].is_array() && source.token(*sites.last().unwrap()) == ";" {
        sites.pop();
    }
    sites
}

// A format string can repeat a capture or use explicit names
// in a different order. The linked sites are the actual inputs.
fn formatted(source: &Source<'_>, d: &Details, item: &Item) {
    let Some((_, rest)) = item.text.split_once(" used to format ") else {
        return;
    };
    let printed = rest.split_once(" ends here").unwrap().0;
    let parts = &item.pieces;
    for links in parts[1..].split(|p| *p == parts[0]) {
        let mut names = vec![];
        for &k in &links[1..] {
            let input = source.token(d.pieces[k - 1][0]);
            let input = input.trim_start_matches("r#").to_owned();
            if !names.contains(&input) {
                names.push(input);
            }
        }
        assert!(!names.is_empty());
        let mut rest = printed;
        for (i, name) in names.iter().enumerate() {
            if i > 0 {
                if names.len() > 2 {
                    rest = rest.strip_prefix(',').unwrap();
                }
                if i + 1 == names.len() {
                    rest = rest.strip_prefix(" and").unwrap();
                }
                rest = rest.strip_prefix(' ').unwrap();
            }
            let Some(after) = rest.trim_start_matches("r#").strip_prefix(name) else {
                panic!("wrong formatting input in {}", item.text)
            };
            rest = after.trim_start_matches(|c| ('₀'..='₉').contains(&c));
        }
        assert!(rest.is_empty());
    }
}

// The number is a position in this particular invocation.
// On each visit read every saved operand, in order. A direct
// loan needs only one token for both the issue and the input.
fn numbered(source: &Source<'_>, d: &Details, item: &Item) {
    #[derive(Debug, PartialEq)]
    enum Input {
        Receiver,
        Only,
        Number(usize),
    }
    let fact = &item.fact;
    let release =
        fact["Release"].is_number() || fact["ReleaseAt"].is_array() || fact["ReleaseOn"].is_array();
    let mut printed = vec![];
    if release {
        let Some((_, rest)) = item.text.split_once(" used for ") else {
            return;
        };
        let mut text = rest.split_once(" ends here").unwrap().0;
        if let Some(args) = text.strip_prefix("the receiver") {
            printed.push(Input::Receiver);
            text = if args.is_empty() {
                ""
            } else {
                args.strip_prefix(" and ").unwrap()
            };
        }
        if text == "the argument" {
            printed.push(Input::Only);
        } else if !text.is_empty() {
            let rest = text.strip_prefix("argument").unwrap();
            let plural = rest.starts_with("s ");
            let numbers = rest
                .trim_start_matches('s')
                .split_whitespace()
                .filter(|&s| s != "and")
                .map(|s| Input::Number(s.trim_end_matches(',').parse().unwrap()))
                .collect::<Vec<_>>();
            assert_eq!(plural, numbers.len() > 1);
            printed.extend(numbers);
        }
    } else {
        let next = if let Some((_, rest)) = item.text.split_once(" for argument ") {
            let (n, next) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit()).unwrap());
            printed.push(Input::Number(n.parse().unwrap()));
            next
        } else if let Some((_, next)) = item.text.split_once(" as its receiver") {
            printed.push(Input::Receiver);
            next
        } else if let Some((_, next)) = item.text.split_once(" for its argument") {
            printed.push(Input::Only);
            next
        } else {
            return;
        };
        assert!(
            fact["Direct"].is_array()
                || fact["DirectAt"].is_number()
                || fact["At"].is_array()
                || fact["Event"].is_number()
        );
        assert!(
            next.starts_with(" until it returns.")
                || next.starts_with(". Its result ")
                || next.starts_with(". Rust takes a slice through the returned reference.")
                || next == ". This borrow stays active through the return.",
            "missing result or return in {}",
            item.text
        );
    }
    // syn separates the receiver from the parenthesized arguments
    // even if the same place supplies both of them.
    let (prefix, ends) = index(source);
    let parts = item.pieces.as_slice();
    let byte = |i: usize| source.bytes(d.pieces[i - 1][0]).start - prefix;
    let position = |call, operand| {
        let head = byte(call);
        let at = byte(operand);
        if ends
            .receivers
            .get(&head)
            .is_some_and(|(r, _)| r.contains(&at))
        {
            return Input::Receiver;
        }
        let args = &ends.fields[&head];
        let i = args.iter().position(|(s, _)| s.contains(&at)).unwrap();
        if args.len() == 1 {
            Input::Only
        } else {
            Input::Number(i + 1)
        }
    };
    assert!(!printed.is_empty());
    if release {
        for links in parts[1..].split(|p| *p == parts[0]) {
            let operands = if links.len() == 1 { links } else { &links[1..] };
            let actual = operands
                .iter()
                .map(|&p| position(parts[0], p))
                .collect::<Vec<_>>();
            assert_eq!(printed, actual, "wrong call argument in {}", item.text);
        }
    } else {
        assert_eq!(
            printed,
            [position(parts[1], parts[0])],
            "wrong call argument in {}",
            item.text
        );
    }
}

pub(super) fn inspect(
    mark: Node<'_, '_>,
    source: &Source<'_>,
    d: &Details,
    transfers: &Transfers,
) -> Option<Bytes> {
    // Read the operand anew, even for the first contact of
    // a payment with different issues on different visits.
    for item in &d.items {
        if let Some((name, _)) = item.text.split_once(" supplies ") {
            let key = &d.pieces[item.pieces[0] - 1];
            if item.fact["Function"].is_number() && source.token(key[0]).starts_with('[') {
                // An element supplying a field has its own sign and
                // arrow. element_copies also checks that transfer.
                indexed_base(source, key);
                assert_eq!(mark.attribute("data-rv-label"), Some(name));
            } else {
                assert_eq!(name, supply(source, key[0]), "{}", item.text);
            }
        }
        numbered(source, d, item);
        formatted(source, d, item);
        let fact = &item.fact;
        if fact["Release"].is_number()
            || fact["ReleaseAt"].is_array()
            || fact["ReleaseOn"].is_array()
        {
            let parts = item.pieces.as_slice();
            let first = d.pieces[parts[0] - 1][0];
            let (prefix, ends) = index(source);
            let anchor = source.bytes(first).start - prefix;
            if let Some(end) = ends
                .initializers
                .get(&anchor)
                .or_else(|| ends.assignments.get(&anchor).map(|write| &write.right))
                .or_else(|| ends.dereferences.get(&anchor))
                .map(|right| right.end + prefix)
                .or_else(|| transfers.indirect.get(&first).copied())
            {
                let row = source.file_line(end - 1);
                assert_eq!(row, number(mark, "data-rv-line"), "{}", item.text);
                if row != first[0] {
                    for links in parts[1..].split(|p| *p == parts[0]) {
                        assert!(
                            links.iter().any(|&i| {
                                let last = *d.pieces[i - 1].last().unwrap();
                                last[0] == row && source.bytes(last).end == end
                            }),
                            "missing end of operand in {}",
                            item.text
                        );
                    }
                }
            }
        }
    }
    // A promise about the next receipt links the place. On
    // every visit the date must be the end of its right side.
    for item in &d.items {
        if let Some((_, promise)) = item.text.split_once(" before it gets a new value") {
            let date = number_in(promise).unwrap();
            let parts = item.pieces.as_slice();
            for payment in parts[1..].split(|p| *p == parts[0]) {
                let target = d.pieces[*payment.last().unwrap() - 1][0];
                assert_eq!(date, assignment_end(source, target), "{}", item.text);
                if date != target[0] {
                    let (prefix, ends) = index(source);
                    let write = &ends.assignments[&(source.bytes(target).start - prefix)];
                    let last = d.pieces[payment[payment.len() - 2] - 1][0];
                    assert_eq!(last[0], date, "{}", item.text);
                    assert_eq!(
                        source.bytes(last).end,
                        write.right.end + prefix,
                        "{}",
                        item.text
                    );
                }
            }
        }
    }
    // The simple clauses below describe one way. The family check
    // compares grouped dates and their supports on the whole page.
    if mark.has_attribute("data-rv-ways") {
        return None;
    }
    let mut transfer = None;
    for i in &d.items {
        let text = &i.text;
        let Some(line) = number_in(text) else {
            continue;
        };
        let links = links(source, d, i);
        let name = mark.attribute("data-rv-label").unwrap();
        let expected = if text.contains(" would make the ") {
            let (_, conflict) = text.split_once(" conflict with the ").unwrap();
            let last = transfers.end(source, links[3]);
            assert_eq!(number_in(conflict), Some(last), "{text}");
            links[2][0]
        } else if text.contains(" From the assignment on L") {
            // The borrowing call cites the assignment. A later row
            // needs the final token of that particular right operand.
            let (prefix, ends) = index(source);
            let assignment = |site| ends.assignments.get(&(source.bytes(site).start - prefix));
            let (&last, earlier) = links.split_last().unwrap();
            if let Some(write) = assignment(last) {
                assert_eq!(last[0], write.end, "missing assignment end in {text}");
                write.end
            } else {
                let &place = earlier.last().unwrap();
                let write = assignment(place).expect("missing assignment site");
                assert_ne!(place[0], write.end, "{text}");
                assert_eq!(last[0], write.end, "{text}");
                assert_eq!(source.bytes(last).end, write.right.end + prefix, "{text}");
                write.end
            }
        } else if text.contains(" no longer restricts ") {
            // The replacement cites the earlier loan.
            links[1][0]
        } else if text.contains(" until it copies ") {
            let [_, index, target] = links.as_slice() else {
                panic!("missing indexed copy links")
            };
            assert!(source.token(*index).starts_with('['));
            assert_eq!(
                transfers.end(source, *index),
                transfers.end(source, *target)
            );
            transfers.end(source, *index)
        } else if text.contains(" ends on L") {
            // Repeated borrowers can have a shared final call. Its
            // link occurs only once among the participating holders.
            links[1..]
                .iter()
                .map(|&at| transfers.end(source, at))
                .max()
                .unwrap()
        } else if text.contains(" used after L") {
            assert_eq!(number(mark, "data-rv-line"), line, "{text}");
            transfers.end(source, links[0])
        } else if i.fact.get("End").is_some() || text.starts_with(&format!("{name} moved ")) {
            if i.fact.get("Between").is_some() {
                links[1][0]
            } else {
                transfer = Some(moved(mark, source, line));
                continue;
            }
        } else if i.fact.get("Event").is_some() || text.contains(" is dropped on L") {
            links[0][0]
        } else {
            // The last link identifies the operation or terminator.
            transfers.end(source, *links.last().unwrap())
        };
        assert_eq!(line, expected, "{text} {links:?}");
    }
    transfer
}

// A by-value method can be labelled on the method through the
// closing parenthesis. Require that exact call on this exact place.
pub(super) fn receiver_move(
    source: &Source<'_>,
    site: &Bytes,
    offset: usize,
    span: &serde_json::Value,
) -> bool {
    let (prefix, ends) = index(source);
    let at = span["byte_start"].as_u64().unwrap() as usize;
    let end = span["byte_end"].as_u64().unwrap() as usize;
    end <= offset
        && at
            .checked_sub(*prefix)
            .and_then(|i| ends.receivers.get(&i))
            .is_some_and(|(receiver, close)| {
                *site == (receiver.start + prefix..receiver.end + prefix) && close + prefix == end
            })
}

#[test]
fn the_move_label_needs_the_receiver_of_that_call() {
    let text = "fn read(a: String, b: String) { a.into_bytes(); b.into_bytes(); }";
    let source = Source {
        text,
        physical: vec![0],
        visible: vec![text.to_owned()],
        tracks: Default::default(),
        ends: Default::default(),
    };
    let a = text.find("a.").unwrap();
    let b = text.find("b.").unwrap();
    let method = b + 2;
    let close = method + "into_bytes()".len();
    let at = |start: usize, end: usize| serde_json::json!({"byte_start":start,"byte_end":end});
    assert!(receiver_move(
        &source,
        &(b..b + 1),
        close,
        &at(method, close)
    ));
    assert!(!receiver_move(
        &source,
        &(a..a + 1),
        close,
        &at(method, close)
    ));
    assert!(!receiver_move(
        &source,
        &(b..b + 1),
        close,
        &at(method, close - 1)
    ));
    assert!(!receiver_move(
        &source,
        &(b..b + 1),
        close,
        &at(method + 1, close)
    ));
}

// Rustc can label a later method on the recipient of a move
// even when the rejected use precedes that call (17/handoff).
// Keep both uses, put braces around the alleged move, and require
// an explicit span on the same operand in the new diagnostic.
pub(super) fn braced(
    source: &Source<'_>,
    site: &Bytes,
    offset: usize,
    stmt: &str,
    inserted: &Bytes,
    original: &[serde_json::Value],
) {
    assert!(site.end <= offset);
    let mut code = source.text.to_owned();
    code.insert(site.end, '}');
    code.insert(site.start, '{');
    assert!(diagnostics(&code).unwrap().is_empty());
    code.insert_str(offset + 2, stmt);
    let errors = diagnostics(&code).unwrap();
    let codes = |items: &[serde_json::Value]| {
        let mut codes: Vec<_> = items
            .iter()
            .map(|e| e["code"]["code"].to_string())
            .collect();
        codes.sort_unstable();
        codes
    };
    assert_eq!(codes(&errors), codes(original));
    let error = errors
        .iter()
        .find(|e| e["code"]["code"] == "E0382")
        .unwrap();
    let spans = error["spans"].as_array().unwrap();
    assert!(spans
        .iter()
        .any(|s| s["is_primary"] == true && covers(s, &(inserted.start + 2..inserted.end + 2))));
    assert!(spans
        .iter()
        .any(|s| s["is_primary"] == false && covers(s, &(site.start + 1..site.end + 1))));
}
