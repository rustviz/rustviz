//! A binding token can do two jobs. In `let (a,b) = row;` it
//! identifies both a column and one projection of row. Recover that
//! projection from the source before reading its label or any date.
use super::*;
use syn::{spanned::Spanned, Pat};
type Token = [usize; 3];

#[derive(Clone)]
enum Component {
    Named(String),
    Position(usize),
    After { at: usize, gap: Bytes },
}

struct Projection {
    subject: Bytes,
    name: Bytes,
    path: Vec<Component>,
}

#[derive(Default)]
pub(super) struct Patterns {
    names: BTreeMap<usize, Projection>,
    whole: BTreeMap<usize, Bytes>,
    pub mutable: BTreeSet<usize>,
    widths: BTreeMap<usize, std::cell::OnceCell<usize>>,
}

impl Patterns {
    pub(super) fn local(&mut self, p: &Pat, body: &syn::Expr) {
        let mut e = body;
        while let syn::Expr::Paren(g) = e {
            e = &g.expr;
        }
        let syn::Expr::Path(v) = e else { return };
        let Some(id) = v.path.get_ident() else { return };
        let mut pat = p;
        loop {
            match pat {
                Pat::Paren(q) => pat = &q.pat,
                Pat::Type(t) => pat = &t.pat,
                Pat::Ident(i) if i.by_ref.is_none() && i.subpat.is_none() => return,
                _ => break,
            }
        }
        self.walk(pat, &id.span().byte_range(), &mut vec![]);
    }

    pub(super) fn arm(&mut self, p: &Pat, mut subject: &syn::Expr) {
        while let syn::Expr::Paren(g) = subject {
            subject = &g.expr
        }
        if let syn::Expr::Path(v) = subject {
            if let Some(id) = v.path.get_ident() {
                self.walk(p, &id.span().byte_range(), &mut vec![])
            }
        }
    }
    fn walk(&mut self, p: &Pat, base: &Bytes, path: &mut Vec<Component>) {
        use Pat::*;
        match p {
            Ident(id) => {
                if path.is_empty() && (id.by_ref.is_some() || id.subpat.is_some()) {
                    self.whole.insert(base.start, id.ident.span().byte_range());
                }
                {
                    let name = id.ident.span().byte_range();
                    self.names.insert(
                        name.start,
                        Projection {
                            subject: base.clone(),
                            name,
                            path: path.clone(),
                        },
                    );
                }
                if let Some((_, q)) = &id.subpat {
                    self.walk(q, base, path)
                }
            }
            Tuple(_) | TupleStruct(_) => {
                let elems = match p {
                    Tuple(t) => &t.elems,
                    TupleStruct(t) => &t.elems,
                    _ => unreachable!(),
                };
                let mut gap: Option<Bytes> = None;
                let mut pos = 0;
                for q in elems {
                    if let Rest(r) = q {
                        let at = r.span().byte_range();
                        self.widths.entry(at.start).or_default();
                        gap = Some(at);
                        continue;
                    }
                    path.push(if let Some(at) = &gap {
                        Component::After {
                            at: pos,
                            gap: at.clone(),
                        }
                    } else {
                        Component::Position(pos)
                    });
                    self.walk(q, base, path);
                    path.pop();
                    pos += 1;
                }
            }
            Struct(s) => {
                for f in &s.fields {
                    let field = match &f.member {
                        syn::Member::Named(n) => Component::Named(n.to_string()),
                        syn::Member::Unnamed(n) => Component::Position(n.index as usize),
                    };
                    path.push(field);
                    self.walk(&f.pat, base, path);
                    path.pop();
                }
            }
            Reference(r) => self.walk(&r.pat, base, path),
            Paren(q) => self.walk(&q.pat, base, path),
            Type(t) => self.walk(&t.pat, base, path),
            _ => {}
        }
    }
}

impl Source<'_> {
    // Keep the actual source address for dates and text. A
    // selection in the pattern is identified by its receiver.
    pub(super) fn occurrence(&self, base: Token, next: Option<Token>) -> Token {
        next.filter(|&n| self.projection(base, n).is_some())
            .unwrap_or(base)
    }

    pub(super) fn supplied_on(&self, at: Token, source: Token) -> usize {
        let (prefix, ends) = dates::index(self);
        let key = self.bytes(at).start - prefix;
        if ends.patterns.names.contains_key(&key) {
            dates::end(self, at)
        } else {
            source[0]
        }
    }
    pub(super) fn incoming(&self, name: Token) -> Option<Bytes> {
        let (prefix, ends) = dates::index(self);
        let base = &ends
            .patterns
            .names
            .get(&(self.bytes(name).start - prefix))?
            .subject;
        Some(prefix + base.start..prefix + base.end)
    }
    pub(super) fn issue_span(&self, at: Token) -> Bytes {
        let site = self.bytes(at);
        let (prefix, ends) = dates::index(self);
        ends.patterns
            .whole
            .get(&(site.start - prefix))
            .map_or(site, |n| n.start + prefix..n.end + prefix)
    }

    // For a move of the whole through "x @ _", the diagnostic can
    // name x. An experiment introducing an intermediate local must
    // put its initializer at the subject, where expressions belong.
    pub(super) fn move_operand(&self, site: &Bytes) -> Bytes {
        let (prefix, ends) = dates::index(self);
        let Some(p) = ends.patterns.names.get(&(site.start - prefix)) else {
            return site.clone();
        };
        assert_eq!(p.name.end + prefix, site.end);
        assert!(p.path.is_empty());
        p.subject.start + prefix..p.subject.end + prefix
    }
    pub(super) fn release_origin(
        &self,
        base: Token,
        sites: impl IntoIterator<Item = Token>,
    ) -> Token {
        // If installation is also the last use, the anchor can be
        // the very selector. The two roles share one numbered link.
        sites
            .into_iter()
            .find(|&p| self.projection(base, p).is_some())
            .unwrap_or(base)
    }
    fn projection(&self, base: Token, name: Token) -> Option<&Projection> {
        if name == base {
            return None;
        }
        let (prefix, ends) = dates::index(self);
        let key = self.bytes(name);
        let p = ends.patterns.names.get(&key.start.checked_sub(*prefix)?)?;
        let b = self.bytes(base);
        (p.subject.start + prefix == b.start
            && p.subject.end + prefix == b.end
            && p.name.end + prefix == key.end)
            .then_some(p)
    }

    pub(super) fn implicit(&self, base: Token, chain: &[Token], suffix: &str) -> bool {
        let &[name] = chain else { return false };
        let Some(p) = self.projection(base, name) else {
            return false;
        };
        assert!(!p.path.is_empty());
        let mut expected = suffix.split('.');
        for step in &p.path {
            let part = expected.next().unwrap();
            match step {
                Component::Named(n) => fields::same(part, n),
                Component::Position(i) => assert_eq!(part, i.to_string()),
                Component::After { at, gap } => {
                    let (prefix, ends) = dates::index(self);
                    let missing = part.parse::<usize>().unwrap().checked_sub(*at).unwrap();
                    let checked = ends.patterns.widths[&gap.start].get_or_init(|| {
                        // The number of skipped fields can depend on an
                        // inferred type. Require rustc to accept the exact
                        // arity with one wildcard per omitted component.
                        assert!(missing <= 4096);
                        let mut code = self.text.to_owned();
                        let start = prefix + gap.start;
                        let mut end = prefix + gap.end;
                        assert_eq!(&code[start..end], "..");
                        if missing == 0 {
                            end += code[end..].find(',').unwrap() + 1;
                        }
                        code.replace_range(start..end, &vec!["_"; missing].join(","));
                        let errors = diagnostics(&code).unwrap();
                        assert!(errors.is_empty(), "wrong omitted fields {errors:?}");
                        missing
                    });
                    assert_eq!(missing, *checked);
                }
            }
        }
        assert!(expected.next().is_none());
        true
    }
}
