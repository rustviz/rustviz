//! Read dates from source occurrences. The same operation can be
//! pictured here and cited in an answer much further down the page.
use super::*;
use syn::{spanned::Spanned, visit::Visit, Expr};

#[derive(Default)]
pub(super) struct Ends {
    pub(super) patterns: patterns::Patterns,
    operations: BTreeMap<usize, usize>,
    selectors: BTreeSet<usize>,
    subscripts: BTreeMap<usize, (Bytes, usize)>,
    entries: BTreeMap<usize, usize>,
    frames: BTreeMap<usize, Bytes>,
    pub(super) subjects: BTreeMap<usize, Address>,
    results: BTreeMap<usize, results::ResultAt>,
    variables: BTreeSet<usize>,
    shared_inputs: BTreeMap<usize, Bytes>,
    temporary_scope: Option<Bytes>,
    assignments: BTreeMap<usize, Assignment>,
    choices: Vec<(Bytes, Vec<Bytes>, bool)>,
    bindings: BTreeMap<usize, usize>,
    initializers: BTreeMap<usize, Bytes>,
    dereferences: BTreeMap<usize, Bytes>,
    macros: Vec<(Bytes, usize)>,
    fields: BTreeMap<usize, Vec<(Bytes, usize)>>,
    receivers: BTreeMap<usize, Bytes>,
    calculations: BTreeMap<(usize, usize), usize>,
    tails: BTreeMap<usize, Tail>,
}

struct Assignment {
    selectors: Vec<Bytes>,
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

pub(super) fn shared_input(source: &Source<'_>, site: &Bytes) -> Option<Bytes> {
    let (prefix, ends) = index(source);
    let r = ends.shared_inputs.get(&(site.start - prefix))?;
    assert!(site.end <= prefix + r.end);
    Some(prefix + r.start..prefix + r.end)
}

pub(super) fn address_name<'a>(expression: &Expr, text: &'a str) -> &'a str {
    let mut e = operand(expression);
    while let Expr::Reference(r) = e {
        e = operand(&r.expr)
    }
    let Expr::Path(path) = e else {
        panic!("not a name at {text}")
    };
    let id = path.path.get_ident().expect("qualified keeper");
    &text[id.span().byte_range()]
}

fn base(mut e: &Expr) -> &Expr {
    while let Expr::Field(f) = operand(e) {
        e = &f.base;
    }
    operand(e)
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

pub(super) mod results;

impl Ends {
    fn subject(&mut self, test: &Expr, scope: Option<Bytes>) {
        let Expr::Reference(p) = ungroup(test) else {
            if let Some(r) = results::subject(test, &self.variables, scope) {
                self.operations
                    .insert(r.token.start, test.span().end().line);
                assert!(self.results.insert(r.token.start, r).is_none());
            }
            return;
        };
        let mut e = operand(&p.expr);
        let mut fields = vec![];
        while let Expr::Field(f) = e {
            fields.push(f.member.span().byte_range());
            e = operand(&f.base);
        }
        let Expr::Path(x) = e else { return };
        let Some(id) = x.path.get_ident() else { return };
        fields.reverse();
        let address = Address {
            root: id.span().byte_range(),
            fields,
            mutable: p.mutability.is_some(),
            test: test.span().byte_range().start,
        };
        self.add(p.and_token, test);
        assert!(self
            .subjects
            .insert(p.and_token.span.byte_range().start, address)
            .is_none());
    }
    fn add(&mut self, token: impl Spanned, value: impl Spanned) {
        self.operations
            .insert(token.span().byte_range().start, value.span().end().line);
    }

    // The link to a field can be a literal in the tail of a block.
    // The value goes into the aggregate when the field is complete.
    fn arm(&mut self, p: &syn::Pat, test: &Expr, body: Bytes, at: usize) {
        let last = test.span().byte_range().end;
        let result = self
            .results
            .range(..last)
            .next_back()
            .map(|(_, r)| r)
            .filter(|r| r.token.end == last);
        if let Some(r) = result {
            self.patterns.open(p, &r.token)
        } else {
            self.patterns.arm(p, test)
        }
        struct Bound<'a>(&'a mut Ends, Bytes, usize);
        impl<'a> Visit<'a> for Bound<'_> {
            fn visit_pat_ident(&mut self, id: &'a syn::PatIdent) {
                let key = id.ident.span().byte_range().start;
                self.0.operations.insert(key, self.2);
                self.0.frames.insert(key, self.1.clone());
                syn::visit::visit_pat_ident(self, id)
            }
        }
        Bound(self, body, at).visit_pat(p)
    }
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
        let place = base(left);
        self.add(place, right);
        let mut target = left;
        let mut selectors = vec![];
        while let Expr::Field(f) = operand(target) {
            selectors.push(f.member.span().byte_range());
            target = &f.base;
        }
        selectors.reverse();
        self.assignments.insert(
            place.span().byte_range().start,
            Assignment {
                selectors,
                right: right.span().byte_range(),
                end: right.span().end().line,
                choice: matches!(ungroup(right), Expr::If(_) | Expr::Match(_)),
            },
        );
    }
}

impl<'a> Visit<'a> for Ends {
    // In Rust 2024 a tail expression has its own temporary
    // scope. syn treats it as the final statement without a
    // semicolon. A match arm ends with its body, before a comma.
    fn visit_stmt(&mut self, s: &'a syn::Stmt) {
        let outer = self.temporary_scope.replace(s.span().byte_range());
        syn::visit::visit_stmt(self, s);
        self.temporary_scope = outer;
    }
    fn visit_arm(&mut self, a: &'a syn::Arm) {
        let outer = self.temporary_scope.replace(a.body.span().byte_range());
        syn::visit::visit_arm(self, a);
        self.temporary_scope = outer;
    }
    fn visit_use_rename(&mut self, rename: &'a syn::UseRename) {
        self.patterns.rename(rename)
    }
    fn visit_variant(&mut self, variant: &'a syn::Variant) {
        self.patterns.variant(variant);
        syn::visit::visit_variant(self, variant)
    }
    fn visit_expr(&mut self, e: &'a Expr) {
        // A write includes the complete right operand. Record it
        // after visiting the dereference on the left.
        syn::visit::visit_expr(self, e);
        if let Some((left, right)) = assignment(e) {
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
                if r.mutability.is_none() {
                    if let Expr::Path(x) = ungroup(&r.expr) {
                        if let Some(id) = x.path.get_ident() {
                            self.shared_inputs
                                .insert(id.span().byte_range().start, e.span().byte_range());
                        }
                    }
                }
                // A temporary can be linked as one complete borrow expression.
                let bytes = e.span().byte_range();
                self.calculations
                    .insert((bytes.start, bytes.end), e.span().end().line);
                // Taking the address of *p uses p without a load.
                let base = base(&r.expr);
                // A nested call can take this address inside a
                // macro. Its date is still that of the base name.
                let start = base.span().start().line;
                self.operations
                    .insert(base.span().byte_range().start, start);
            }
            Expr::Call(c) => self.inputs(operand(&c.func), e, c.args.iter()),
            Expr::Struct(s) => self.inputs(&s.path, e, s.fields.iter().map(|f| &f.expr)),
            Expr::Tuple(t) => self.inputs(e, e, t.elems.iter()),
            Expr::Path(_) => self.add(e, e),
            Expr::Field(f) => {
                self.selectors.insert(f.member.span().byte_range().start);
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
                if let Expr::Let(test) = choice.cond.as_ref() {
                    self.subject(&test.expr, Some(choice.then_branch.span().byte_range()));
                    self.arm(
                        &test.pat,
                        &test.expr,
                        choice.then_branch.span().byte_range(),
                        choice.then_branch.span().start().line,
                    );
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
                self.subject(&choice.expr, self.temporary_scope.clone());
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
                    self.arm(
                        &arm.pat,
                        &choice.expr,
                        arm.body.span().byte_range(),
                        arm.pat.span().end().line,
                    );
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
                    m.receiver.span().byte_range(),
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
            }
            _ => {}
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.add(&m.path, m);
        // Open explicit format operands, including a named one.
        // Work backwards. A final sequence of places can be
        // addressed together when the invocation is complete.
        // A call to their right requires their addresses earlier.
        use syn::punctuated::Punctuated;
        if let Ok(args) = m.parse_body_with(Punctuated::<Expr, syn::Token![,]>::parse_terminated) {
            if matches!(args.first().map(ungroup), Some(Expr::Lit(l)) if matches!(l.lit, syn::Lit::Str(_)))
            {
                let mut later_call = false;
                for e in args.iter().skip(1).rev() {
                    let value = match e {
                        Expr::Assign(a) => ungroup(&a.right),
                        _ => ungroup(e),
                    };
                    self.visit_expr(value);
                    match value {
                        Expr::Call(_) | Expr::MethodCall(_) => later_call = true,
                        Expr::Field(_) | Expr::Path(_) if !later_call => {
                            let base = base(value);
                            self.add(base, m);
                        }
                        _ => {}
                    }
                }
            }
        }
        // A capture linked inside the template belongs to the
        // whole invocation, also for an imported macro.
        self.macros
            .push((m.span().byte_range(), m.span().end().line));
    }

    fn visit_pat_ident(&mut self, id: &'a syn::PatIdent) {
        if id.mutability.is_some() && id.by_ref.is_none() {
            self.patterns
                .mutable
                .insert(id.ident.span().byte_range().start);
        }
        syn::visit::visit_pat_ident(self, id)
    }
    fn visit_local(&mut self, l: &'a syn::Local) {
        syn::visit::visit_local(self, l);
        if let Some(init) = &l.init {
            self.patterns.local(&l.pat, &init.expr);
        }
        let pat = match &l.pat {
            syn::Pat::Type(t) => &*t.pat,
            other => other,
        };
        let Some(init) = &l.init else { return };
        if let syn::Pat::Ident(
            id @ syn::PatIdent {
                by_ref: None,
                subpat: None,
                ..
            },
        ) = pat
        {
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
            return;
        }
        // Each name of the pattern receives its value at the subject,
        // even if that name is also the last use of a reference.
        struct Applied<'v> {
            ends: &'v mut Ends,
            subject: &'v Expr,
        }
        impl<'tree> Visit<'tree> for Applied<'_> {
            fn visit_pat_ident(&mut self, id: &'tree syn::PatIdent) {
                self.ends.add(&id.ident, self.subject);
                syn::visit::visit_pat_ident(self, id);
            }
        }
        Applied {
            ends: self,
            subject: ungroup(&init.expr),
        }
        .visit_pat(pat);
    }
}

pub(super) fn index<'a>(source: &'a Source<'_>) -> &'a (usize, Ends) {
    source.ends.get_or_init(|| {
        let file = syn::parse_file(source.text).unwrap();
        let prefix = file.shebang.as_deref().map_or(0, str::len);
        let mut ends = Ends::default();
        ends.variables = source
            .variables
            .iter()
            .map(|&t| source.bytes(t).start - prefix)
            .collect();
        ends.visit_file(&file);
        (prefix, ends)
    })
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

pub(super) fn assignment_end(source: &Source<'_>, target: [usize; 3]) -> usize {
    let (prefix, ends) = index(source);
    ends.assignments[&(source.bytes(target).start - prefix)].end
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
                .find(|(span, _)| span.contains(&key))
                .map(|&(_, row)| row)
        })
        .unwrap_or_else(|| source.file_line(byte))
}

// The operator is a link on a test and on its own pattern
// transfers. Recover the place from syntax before reading either.
pub(super) struct Address {
    pub root: Bytes,
    pub fields: Vec<Bytes>,
    pub mutable: bool,
    pub test: usize,
}

impl Source<'_> {
    fn test_token(&self, p: &Bytes) -> [usize; 3] {
        let offset = index(self).0;
        let row = self.file_line(offset + p.start);
        let units = |end| {
            self.text[self.physical[row - 1]..offset + end]
                .encode_utf16()
                .count()
        };
        let token = [row, units(p.start), units(p.end)];
        assert_eq!(self.bytes(token), offset + p.start..offset + p.end);
        token
    }

    // A named restriction starts at the read above dispatch.
    // Several arrows in the arms can receive this very address.
    pub(super) fn address_read(&self, d: &Details) -> Option<([usize; 3], bool)> {
        let (offset, index) = index(self);
        let first = d.items.first()?;
        if !matches!(first.fact["At"][2].as_str(), Some("Read" | "Borrow")) {
            return None;
        }
        let token = |p: usize| d.pieces[p - 1][0];
        let operator = token(*first.pieces.last()?);
        let key = self.bytes(operator).start.checked_sub(*offset)?;
        let s = index.subjects.get(&key)?;
        let base = token(first.pieces[0]);
        (self.test_token(&s.root) == base
            && first.pieces.len() == 2 + usize::from(!s.fields.is_empty()))
        .then_some((base, s.mutable))
    }
    pub(super) fn borrowed_base(&self, n: [usize; 3]) -> Option<[usize; 3]> {
        let (prefix, ends) = index(self);
        if ends.subjects.is_empty() {
            return None;
        }
        let a = ends.subjects.get(&(self.incoming(n)?.start - prefix))?;
        Some(self.test_token(&a.root))
    }
}

type Recipients<'a> = BTreeMap<&'a str, ([usize; 3], bool, bool, u64)>;
fn recipients<'a>(
    source: &Source<'_>,
    headers: &loans::Headers<'a>,
    operator: [usize; 3],
    test: usize,
    legs: &[u64],
) -> Recipients<'a> {
    let (prefix, ends) = index(source);
    let mut expected = BTreeMap::new();
    for (&slot, &(_, _, token, is_ref, mutable, _)) in headers {
        if source.incoming(token) != Some(source.bytes(operator)) {
            continue;
        }
        let body = &ends.frames[&(source.bytes(token).start - prefix)];
        let leg = (0..legs.len())
            .position(|leg| arm(source, test, leg).0 == (prefix + body.start..prefix + body.end))
            .unwrap();
        assert!(expected
            .insert(slot, (token, is_ref, mutable, legs[leg]))
            .is_none());
    }

    expected
}

// Every selected leg has a precise set of recipients. All its
// arrows must start on the same column as the read *above* the
// fork. A whole binding need not carry a field label.
pub(super) fn borrowed(
    group: Node<'_, '_>,
    source: &Source<'_>,
    headers: &loans::Headers<'_>,
    paths: &BTreeMap<usize, Vec<u64>>,
    bounds: &BTreeMap<usize, (usize, usize)>,
) {
    let (prefix, ends) = index(source);
    for (&key, a) in &ends.subjects {
        let test = prefix + a.test;
        let Some(legs) = paths.get(&test) else {
            continue;
        };
        let (top, bottom) = bounds[&test];
        let base = source.test_token(&a.root);
        let operator = source.test_token(&(key..key + 1));
        assert_eq!(source.token(operator), "&");
        let expected = recipients(source, headers, operator, test, legs);
        let mut seen = BTreeSet::new();
        let mut column = None;
        let all = legs.iter().fold(0, |m, w| m | w);
        let mut reads = 0;
        for m in group
            .children()
            .filter(|n| matches!(n.attribute("data-rv-kind"), Some("dot" | "arrow")))
        {
            let d = caption(m, source);
            let item = &d.items[0];
            if !item.fact["At"].is_array() || d.pieces[item.pieces[0] - 1] != [base] {
                continue;
            }
            let from = m.attribute("data-rv-var").unwrap();
            let site = |i: usize| d.pieces[item.pieces[i] - 1][0];
            let fields = usize::from(!a.fields.is_empty());
            let transfer = site(1) != operator && source.occurrence(base, Some(site(1))) != base;
            if transfer && m.attribute("data-rv-kind") == Some("dot") && expected.contains_key(from)
            {
                continue;
            }
            assert_eq!(*column.get_or_insert(from), from);
            assert_eq!(item.pieces.len(), 2 + usize::from(transfer) + fields);
            assert_eq!(site(item.pieces.len() - 1), operator);
            if fields != 0 {
                let parts = &d.pieces[item.pieces[item.pieces.len() - 2] - 1];
                assert!(parts
                    .iter()
                    .copied()
                    .eq(a.fields.iter().map(|p| source.test_token(p))));
            }
            let on = mask(m, "data-rv-ways");
            if let Some(to) = m.attribute("data-rv-to") {
                let (dest, is_ref, mutable, ways) = expected[to];
                assert!(transfer && site(1) == dest && on == ways && seen.insert(to));
                let shaft = m
                    .children()
                    .find(|p| p.attribute("class") == Some("shaft arrow-shaft"))
                    .unwrap();
                assert_eq!(
                    m.attribute("data-rv-event"),
                    Some(if is_ref { "borrow" } else { "copy" })
                );
                let y = track(shaft).next().unwrap();
                assert!(top < y && y < bottom);
                if is_ref {
                    assert!(!mutable || a.mutable);
                    assert_eq!(number(shaft, "stroke-width"), if mutable { 4 } else { 2 });
                }
            } else {
                assert!(!m.children().any(|p| p.has_tag_name("path")));
                let y = number(m.first_element_child().unwrap(), "cy");
                if !transfer {
                    assert_eq!(on, all);
                    assert!(y <= top && item.text.ends_with(" is read here."));
                    reads += 1;
                }
            }
        }
        assert_eq!(reads, 1);
        assert!(seen.into_iter().eq(expected.into_keys()));
    }
}

// Every part of a charge to storage has the date of this
// particular close. Its other links can be much earlier.
fn close(
    declared: [usize; 3],
    mark: Node<'_, '_>,
    source: &Source<'_>,
    d: &Details,
    row: usize,
    at: usize,
) {
    let slot = d.items[at].fact["End"].as_u64().unwrap();
    assert_eq!(mark.attribute("data-rv-kind"), Some("dot"));
    let links = links(source, d, &d.items[at]);
    let brace = links[0];
    let (prefix, ends) = index(source);
    let start = source.bytes(declared).start - prefix;
    if let Some(range) = ends.frames.get(&start).or_else(|| {
        ends.results
            .get(&start)
            .map(|s| s.scope.as_ref().expect("result has no enclosing statement"))
    }) {
        // Take the closing delimiter of a group, or the complete
        // final token of a bare expression, including a long name.
        let a = prefix + range.start;
        let value = &source.text[a..prefix + range.end];
        let stream = value.parse::<proc_macro2::TokenStream>().unwrap();
        let token = match stream.into_iter().last().unwrap() {
            proc_macro2::TokenTree::Group(g) => g.span_close(),
            t => t.span(),
        };
        let end = token.byte_range();
        let last = value.rfind('\n').map_or(0, |n| n + 1);
        assert_eq!(source.bytes(brace), a + end.start.max(last)..a + end.end);
    } else {
        assert_eq!(source.token(brace), "}");
    }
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
    pub(super) declarations: BTreeMap<String, [usize; 3]>,
    last: BTreeMap<([usize; 3], [usize; 3]), u64>,
    separate: BTreeSet<([usize; 3], [usize; 3])>,
    ends: BTreeMap<[usize; 3], ([usize; 3], usize)>,
    borrowed: BTreeMap<[usize; 3], (u64, String)>,
    storage: BTreeMap<[usize; 3], usize>,
    recipients: BTreeMap<[usize; 3], String>,
    inputs: BTreeMap<String, BTreeSet<[usize; 3]>>,
}

impl Transfers {
    pub(super) fn record(&mut self, source: &Source<'_>, mark: Node<'_, '_>, d: &Details) {
        for item in &d.items {
            let parts = operands(source, d, item);
            let &[a, b, ..] = parts.as_slice() else {
                continue;
            };
            let pair = (d.pieces[a - 1][0], d.pieces[b - 1][0]);
            if mark.attribute("data-rv-kind") == Some("arrow") {
                let from = mark
                    .attribute("data-rv-label")
                    .unwrap()
                    .split('.')
                    .next()
                    .unwrap();
                self.inputs
                    .entry(from.to_owned())
                    .or_default()
                    .extend(parts.iter().map(|&i| d.pieces[i - 1][0]));
            }
            if mark.attribute("data-rv-event") == Some("borrow") {
                let origin = source.occurrence(pair.0, Some(pair.1));
                self.recipients.insert(
                    origin,
                    mark.attribute("data-rv-to-label").unwrap().to_owned(),
                );
                if let Some(id) = item.fact["Event"].as_u64() {
                    let name = mark
                        .attribute("data-rv-label")
                        .unwrap()
                        .split('.')
                        .next()
                        .unwrap();
                    assert!(self
                        .borrowed
                        .insert(origin, (id, name.to_owned()))
                        .is_none());
                }
            }
            if item.fact["Storage"].is_array() {
                // A use after the pointer closes keeps its loan,
                // even though the arrow cannot reach this column.
                let name = mark.attribute("data-rv-label").unwrap();
                for &n in &parts {
                    let at = d.pieces[n - 1][0];
                    if self.borrowed.get(&at).is_some_and(|(_, b)| b == name) {
                        self.storage.insert(at, number(mark, "data-rv-line"));
                    }
                }
            }
            if item.fact["Release"].is_number() && mark.attribute("data-rv-kind") == Some("dot") {
                let date = (pair.0, number(mark, "data-rv-line"));
                let origin =
                    source.release_origin(pair.1, parts.iter().map(|&i| d.pieces[i - 1][0]));
                assert_eq!(
                    *self.ends.entry(origin).or_insert(date),
                    date,
                    "two ends of one loan"
                );
            }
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
            close(
                self.declarations[mark.attribute("data-rv-var").unwrap()],
                mark,
                source,
                d,
                row,
                at,
            );
        }
        let (prefix, ends) = index(source);
        let key = |at| source.bytes(at).start - prefix;
        for item in &d.items[..stop.unwrap_or(d.items.len())] {
            let parts = operands(source, d, item);
            let links: Vec<_> = parts.iter().map(|&i| &d.pieces[i - 1]).collect();
            let first = links[0];
            let at = first[0];
            let fact = &item.fact;
            let event = fact["Event"].as_u64();
            let prior = fact["Prior"].as_u64().map(|id| id as usize - prefix);
            // On a straight page the old occupant has its own Event
            // on the write dot, anchored at the left side itself.
            let direct = event.is_some()
                && mark.attribute("data-rv-kind") == Some("dot")
                && mark.has_attribute("data-rv-drop")
                && ends.assignments.contains_key(&key(at));
            if let Some(dest) = prior.or_else(|| direct.then(|| key(at))) {
                let write = &ends.assignments[&dest];
                if !write.selectors.is_empty() {
                    // The written left side fixes the minimum depth,
                    // even when every mark is on the parent column.
                    let [root, field] = item.pieces[..] else {
                        panic!("incomplete target")
                    };
                    let [base] = d.pieces[root - 1][..] else {
                        panic!("split root")
                    };
                    assert_eq!(key(base), dest);
                    let places = &d.pieces[field - 1];
                    let spans = places
                        .iter()
                        .map(|&site| {
                            let span = source.bytes(site);
                            span.start - prefix..span.end - prefix
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(write.selectors, spans, "{}", item.text);
                    let label = mark.attribute("data-rv-label").unwrap();
                    let root = label.split('.').next().unwrap();
                    let path = places.iter().map(|&s| source.token(s)).collect::<Vec<_>>();
                    fields::replacement(root, &path, &item.text);
                }
            }
            let expected = if event.is_some() || fact["At"].is_array() {
                let start = key(at);
                let stop = source.bytes(*first.last().unwrap()).end - prefix;
                let mut date = ends
                    .calculations
                    .get(&(start, stop))
                    .or_else(|| ends.bindings.get(&start))
                    .copied()
                    .unwrap_or_else(|| end(source, at));
                if let Some(tail) = ends.tails.get(&start) {
                    if tail.unit(source, *prefix) {
                        date = tail.close;
                    }
                }
                if let [_, second, rest @ ..] = links.as_slice() {
                    let to = second[0];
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
                    // A one-segment pattern such as None can be a
                    // constructor. Only a receiving column binds.
                    if let Some(binding) = ends
                        .frames
                        .get(&key(to))
                        .filter(|_| self.declarations.values().any(|&id| id == to))
                    {
                        assert!(binding.start > start && source.occurrence(at, Some(to)) == to);
                        date = ends.operations[&key(to)];
                    } else if receipt {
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
            } else if let Some(id) = fact["RemainingAt"].as_u64() {
                // The final selector distinguishes the outgoing source
                // from an installation on the same dot. Check the pair
                // against the already dated transfer. An overwritten
                // value can have its own drop there as well.
                assert_eq!(mark.attribute("data-rv-kind"), Some("dot"));
                let &last = item.pieces.last().unwrap();
                let selector = &d.pieces[last - 1];
                assert_eq!(source.bytes(*selector.last().unwrap()).start, id as usize);
                assert!(selector
                    .iter()
                    .all(|&s| ends.selectors.contains(&key(s)) || {
                        let root = d.pieces[item.pieces[item.pieces.len() - 2] - 1][0];
                        source.occurrence(root, Some(s)) == s && root != s
                    }));
                let pairs = item.pieces.chunks_exact(2);
                assert!(pairs.remainder().is_empty());
                for pair in pairs {
                    let base = d.pieces[pair[0] - 1][0];
                    if ends.assignments.contains_key(&key(base)) {
                        assert_eq!(row, assignment_end(source, base));
                    }
                    assert!(
                        d.items.iter().take_while(|i| i.fact != *fact).any(|i| {
                            (i.fact["At"].is_array()
                                || i.fact["StoreAt"].is_number()
                                || i.fact["Element"].is_array())
                                && i.pieces.contains(&pair[0])
                                && i.pieces.contains(&pair[1])
                        }),
                        "missing source or receipt for {} in {:?}",
                        item.text,
                        item.pieces
                    );
                }
                continue;
            } else if let Some(id) = fact["Remaining"].as_u64() {
                // The balance belongs to this very change. The
                // move inside a record can wait for the installation.
                assert_eq!(mark.attribute("data-rv-kind"), Some("dot"));
                let prior = d.items.iter().take_while(|i| i.fact != *fact);
                if let Some(target) = links
                    .iter()
                    .find(|link| ends.assignments.contains_key(&key(link[0])))
                {
                    // The arrow can carry the source event. The
                    // additional installation follows any old drop.
                    let dest = target[0];
                    assert_eq!(row, assignment_end(source, dest));
                    assert!(
                        prior
                            .filter_map(|i| i.fact["Event"].as_u64().map(|k| (i, k)))
                            .any(|(i, k)| k <= id
                                && i.pieces.iter().any(|&j| d.pieces[j - 1][0] == dest)),
                        "balance without its receipt in {}",
                        item.text
                    );
                } else {
                    assert!(
                        prior
                            .into_iter()
                            .any(|i| i.fact["Event"].as_u64() == Some(id)
                                && i.pieces.starts_with(&item.pieces)),
                        "balance without its source in {}",
                        item.text
                    );
                }
                continue;
            } else if let Some(id) = fact["StoreAt"].as_u64().or_else(|| fact["Prior"].as_u64()) {
                // On a branching drawing a separate installation
                // names its destination, even if its first link goes
                // back to an earlier move on the chosen arm.
                let dest = id as usize - prefix;
                ends.operations[&dest]
            } else if fact["TestEnd"].is_array() {
                links[1][0][0]
            } else if fact["ReleaseAt"].is_array() || fact["ReleaseOn"].is_array() {
                ends.entries
                    .get(&key(at))
                    .copied()
                    .unwrap_or_else(|| end(source, at))
            } else if fact["Release"].is_number()
                || fact["Direct"].is_array()
                || fact["DirectAt"].is_number()
            {
                end(source, at)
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
                    let base = d.pieces[item.pieces[0] - 1][0];
                    let selected =
                        source.occurrence(base, item.pieces.get(1).map(|&k| d.pieces[k - 1][0]));
                    last = last.max(Some((height, base, selected)));
                }
            }
        }
    }
    let (_, at, selected) = last.expect("missing move");
    assert_eq!(end(source, selected), line, "move of {slot:?} at {at:?}");
    source.issue_span(selected)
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

// The root and all its projections form one operand. Fields
// have their own link so that every selector can be checked.
fn operands(source: &Source<'_>, d: &Details, item: &Item) -> Vec<usize> {
    let (prefix, ends) = index(source);
    item.pieces
        .iter()
        .copied()
        .filter(|&i| {
            let start = source.bytes(d.pieces[i - 1][0]).start - prefix;
            !ends.selectors.contains(&start)
        })
        .collect()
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
    let parts = operands(source, d, item);
    let byte = |i: usize| source.bytes(d.pieces[i - 1][0]).start - prefix;
    let position = |call, operand| {
        let head = byte(call);
        let at = byte(operand);
        if ends.receivers.get(&head).is_some_and(|r| r.contains(&at)) {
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
            let origin = d.pieces[links[0] - 1][0];
            let projection = links
                .get(1)
                .is_some_and(|&i| source.occurrence(origin, Some(d.pieces[i - 1][0])) != origin);
            let operands = if links.len() == 1 {
                links
            } else {
                &links[1 + usize::from(projection)..]
            };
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
    places: &fields::Places<'_>,
) -> Option<Bytes> {
    // Read the operand anew, even for the first contact of
    // a payment with different issues on different visits.
    for item in &d.items {
        if let Some((name, _)) = item.text.split_once(" supplies ") {
            assert_eq!(
                name,
                supply(source, d.pieces[item.pieces[0] - 1][0]),
                "{}",
                item.text
            );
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
            if let Some(right) = ends
                .initializers
                .get(&anchor)
                .or_else(|| ends.assignments.get(&anchor).map(|write| &write.right))
                .or_else(|| ends.dereferences.get(&anchor))
            {
                let end = right.end + prefix;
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
        // A record answer names each missing place and each
        // outstanding loan separately. A selector in a heading
        // can even refer to an occurrence later than this answer.
        let record = i.fact["Gap"].is_array()
            && (text.contains(" as a whole.")
                || text.matches("This borrow ends on L").count() > 1
                || name.contains('.') && text.contains("This borrow ends on L"));
        if record {
            let mut dates = vec![];
            for sentence in text.split(". ") {
                if let Some(date) = sentence.strip_prefix("This borrow ends on L") {
                    dates.push(date.trim_end_matches('.').parse::<usize>().unwrap());
                } else if let Some((subject, date)) = sentence.split_once(" moved on L") {
                    let row: usize = date.trim_end_matches('.').parse().unwrap();
                    assert!(
                        links.iter().any(|base| {
                            places.selected.get(base).is_some_and(|(suffix, place)| {
                                subject == place
                                    && source.supplied_on(*base, places.origin(base)) == row
                                    && d.pieces.contains(suffix)
                                    && d.pieces.contains(&vec![places.origin(base)])
                            })
                        }),
                        "no move of {subject} on {row} in {text}"
                    );
                }
            }
            // An occurrence used for the heading is linked once,
            // possibly before the other issues. Recover issue order
            // from the transfers, independent of both link order
            // and the order of the ends.
            let mut charges = BTreeMap::new();
            for base in &links {
                let Some((id, owner)) = transfers.borrowed.get(base) else {
                    continue;
                };
                // A second, shorter loan can have the same end
                // and supply a holder of this field (e.g. println!
                // borrowing the reference r). Its issue belongs to
                // r's answer. Here count only issues of this root.
                if owner != name.split('.').next().unwrap() {
                    continue;
                }
                if let Some((last, row)) = transfers.ends.get(base) {
                    if links.contains(last) {
                        charges.insert(id, *row);
                    }
                } else if let Some(close) = transfers.storage.get(base) {
                    let later: BTreeSet<_> = links
                        .iter()
                        .filter(|t| {
                            t[0] > *close
                                && transfers.inputs[&transfers.recipients[base]].contains(*t)
                        })
                        .map(|t| end(source, *t))
                        .collect();
                    assert_eq!(later.len(), 1, "missing final use after storage in {text}");
                    charges.insert(id, *later.first().unwrap());
                }
            }
            let actual = charges.into_values().collect::<Vec<_>>();
            assert_eq!(dates, actual, "{text} {links:?}");
            continue;
        }
        let expected = if text.contains(" would make the ") {
            let (_, conflict) = text.split_once(" conflict with the ").unwrap();
            let last = end(source, links[3]);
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
            assert_eq!(end(source, *index), end(source, *target));
            end(source, *index)
        } else if text.contains(" ends on L") {
            // Repeated borrowers can have a shared final call. Its
            // link occurs only once among the participating holders.
            operands(source, d, i)
                .into_iter()
                .skip(1)
                .map(|n| end(source, d.pieces[n - 1][0]))
                .max()
                .unwrap()
        } else if text.contains(" used after L") {
            assert_eq!(number(mark, "data-rv-line"), line, "{text}");
            end(source, links[0])
        } else if i.fact.get("End").is_some() || text.starts_with(&format!("{name} moved ")) {
            if i.fact.get("Between").is_some() {
                end(source, source.occurrence(links[1], links.get(2).copied()))
            } else {
                transfer = Some(moved(mark, source, line));
                continue;
            }
        } else if i.fact.get("Event").is_some() || text.contains(" is dropped on L") {
            links[0][0]
        } else {
            // The last link identifies the operation or terminator.
            end(source, *links.last().unwrap())
        };
        assert_eq!(line, expected, "{text} {links:?}");
    }
    transfer
}

// Rustc can label a later method on the recipient of a move
// even when the rejected use precedes that call (17/handoff).
// Keep both uses. Give the alleged move its own let inside
// a block and require a span on that very operand. Bare braces
// can still leave the method's name as the only secondary span.
pub(super) fn braced(
    source: &Source<'_>,
    site: &Bytes,
    offset: usize,
    stmt: &str,
    inserted: &Bytes,
    original: &[serde_json::Value],
) {
    let site = source.move_operand(site);
    assert!(site.end <= offset);
    let mut code = source.text.to_owned();
    let mut fresh = "__rv_moved".to_owned();
    while source.text.contains(&fresh) {
        fresh.push('_');
    }
    let before = format!("{{let {fresh} = ");
    let after = format!("; {fresh}}}");
    let shift = before.len() + after.len();
    code.insert_str(site.end, &after);
    code.insert_str(site.start, &before);
    assert!(diagnostics(&code).unwrap().is_empty());
    code.insert_str(offset + shift, stmt);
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
        .any(|s| s["is_primary"] == true
            && covers(s, &(inserted.start + shift..inserted.end + shift))));
    assert!(spans.iter().any(|s| s["is_primary"] == false
        && covers(s, &(site.start + before.len()..site.end + before.len()))));
}
