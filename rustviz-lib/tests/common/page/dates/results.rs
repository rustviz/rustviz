//! A result inspected by a pattern has either a sign and one
//! receipt on each binding, or its own column with a destruction.
//! Find the occurrences in the source first. The title of a column
//! cannot by itself make a drop due there.
use super::*;

type Token = [usize; 3];

pub(super) struct ResultAt {
    test: usize,
    pub token: Bytes,
    pub scope: Option<Bytes>,
    name: Bytes,
    tail: &'static str,
}

pub(super) fn subject(
    test: &Expr,
    variables: &BTreeSet<usize>,
    scope: Option<Bytes>,
) -> Option<ResultAt> {
    let call = |empty| if empty { "()" } else { "(…)" };
    let (name, tail) = match ungroup(test) {
        Expr::Call(c) => {
            let Expr::Path(f) = ungroup(&c.func) else {
                return None;
            };
            (&f.path.segments.last()?.ident, call(c.args.is_empty()))
        }
        Expr::Struct(s) => (
            &s.path.segments.last()?.ident,
            if s.fields.is_empty() { "{}" } else { "{…}" },
        ),
        Expr::MethodCall(m) => (&m.method, call(m.args.is_empty())),
        Expr::Path(x) => {
            let i = &x.path.segments.last()?.ident;
            // A use of a local must be linked to its column in
            // the code. The spelling alone cannot distinguish it
            // from a unit constructor in scope.
            if variables.contains(&i.span().byte_range().start) {
                return None;
            }
            (i, "")
        }
        _ => return None,
    };
    let name = name.span().byte_range();
    let span = test.span().byte_range();
    let token = if name.end == span.end {
        name.clone()
    } else {
        span.end - 1..span.end
    };
    Some(ResultAt {
        test: span.start,
        scope,
        token,
        name,
        tail,
    })
}

impl Source<'_> {
    pub(in super::super) fn result_input(&self, binding: Token) -> Option<Token> {
        let (prefix, ends) = index(self);
        let b = self.incoming(binding)?;
        let r = ends.results.get(&(b.start - prefix))?;
        assert_eq!(r.token.end + prefix, b.end);
        Some(self.test_token(&r.token))
    }
}

// A ref binding on a result with no destruction, e.g. Some(1)
// matched by Some(ref mut n). Follow its dot in the same way as
// an arrow arriving at a name. Check the sign and leg in check().
pub(in super::super) fn suppliers<'a>(
    group: Node<'a, 'a>,
    source: &Source<'_>,
    suppliers: &mut loans::Suppliers<'a>,
    exclusive: &mut BTreeSet<Token>,
) {
    if index(source).1.results.is_empty() {
        return;
    }
    let mut columns = BTreeSet::new();
    let mut pointers = BTreeMap::new();
    for m in group
        .children()
        .filter(|m| m.attribute("data-rv-kind") == Some("header"))
    {
        let d = caption(m, source);
        let decl = d.pieces[0][0];
        columns.insert(decl);
        let slot = m.attribute("data-rv-var").unwrap();
        let name = m.attribute("data-rv-label").unwrap();
        if let Some(ty) = d.items[0].text.strip_prefix(&format!("{name}: &")) {
            if let Some(input) = source.result_input(decl) {
                assert!(pointers
                    .insert(slot, (decl, input, ty.starts_with("mut ")))
                    .is_none())
            }
        }
    }
    for dot in group
        .children()
        .filter(|m| m.attribute("data-rv-kind") == Some("dot"))
    {
        let to = dot.attribute("data-rv-var").unwrap();
        let Some(&(issue, input, mutable)) = pointers.get(to) else {
            continue;
        };
        if columns.contains(&input) {
            continue;
        }
        let d = caption(dot, source);
        if d.pieces.first() != Some(&vec![input]) {
            continue;
        }
        assert_eq!(d.items[0].fact["At"][2], "Borrow");
        assert_eq!(d.pieces[1], [issue]);
        if mutable {
            exclusive.insert(issue);
        }
        let at = positions::center(dot, "dot");
        let supply = loans::Supply {
            at,
            from: "subject",
            binding: None,
            issue: Some(issue),
        };
        for visit in visits(dot) {
            assert!(suppliers
                .entry((to, visit))
                .or_default()
                .insert(at, supply)
                .is_none());
        }
    }
}

#[derive(Default)]
pub(in super::super) struct Column {
    test: usize,
    operator: usize,
    conditional: bool,
    ring: Option<(u64, usize)>,
    first: Option<(u64, usize)>,
    read: Option<(u64, usize)>,
    exits: Vec<(u64, usize)>,
    drop: bool,
}

pub(in super::super) fn header<'a>(
    source: &Source<'_>,
    token: Token,
    name: &str,
    d: &'a Details,
) -> Option<(&'a str, Column)> {
    let (prefix, ends) = index(source);
    let operator = source.bytes(token).start;
    let result = ends.results.get(&(operator - prefix))?;
    assert_eq!(source.test_token(&result.token), token);
    let test = prefix + result.test;
    let base = source.token(source.test_token(&result.name)) + result.tail;
    let rank = name.strip_prefix(&base).unwrap();
    assert!(!rank.starts_with('₀') && rank.chars().all(|c| ('₀'..='₉').contains(&c)));
    assert_eq!(d.items.len(), 1);
    assert_eq!(d.pieces, [vec![token]]);
    let ty = d.items[0]
        .text
        .strip_prefix(&format!("{name} is a temporary of type "))
        .unwrap()
        .strip_suffix('.')
        .unwrap();
    assert!(!ty.is_empty() && !ty.starts_with('&'));
    Some((
        ty,
        Column {
            test,
            operator,
            conditional: !arm(source, test, 0).1,
            ..Column::default()
        },
    ))
}

impl Column {
    pub(in super::super) fn upper(
        &mut self,
        site: usize,
        ways: u64,
        y: usize,
        count: usize,
    ) -> bool {
        if !self.conditional || site != self.test {
            return false;
        }
        assert_eq!(count, 1);
        assert!(self.ring.replace((ways, y)).is_none());
        true
    }
    pub(in super::super) fn dot(&mut self, d: &Details, ways: u64, y: usize, destruction: bool) {
        if self.first.is_none_or(|(_, at)| y < at) {
            self.first = Some((ways, y));
        }
        let fact = &d.items[0].fact;
        if destruction {
            assert!(fact["End"].is_number());
            self.drop = true;
        }
        if fact["At"][0].as_u64() == Some(self.operator as u64)
            && fact["At"][2] == "Read"
            && d.pieces.len() == 1
        {
            assert!(self.read.replace((ways, y)).is_none())
        } else if fact["End"].is_number() {
            assert!(d.items[0]
                .text
                .starts_with("The temporary goes out of scope."));
            self.exits.push((ways, y));
        }
    }
    fn verify(self, legs: &[u64], all: u64, top: usize, bottom: usize) {
        let (first, received) = self.first.unwrap();
        let (present, at) = self.read.expect("untested result");
        assert_eq!((first, present), (all, all));
        assert!(received < at && at <= top && self.drop);
        if self.conditional {
            assert_eq!(self.ring, Some((all, top)));
            assert_eq!(self.exits.len(), 2);
            for &leg in legs {
                assert!(self
                    .exits
                    .iter()
                    .any(|&(on, y)| on == leg && top < y && y < bottom));
            }
        } else {
            let [(ways, end)] = self.exits[..] else {
                panic!("match needs a common end")
            };
            assert_eq!(ways, all);
            assert!(end > bottom);
        }
    }
}

pub(in super::super) fn check(
    group: Node<'_, '_>,
    source: &Source<'_>,
    headers: &loans::Headers<'_>,
    mut columns: BTreeMap<&str, Column>,
    paths: &BTreeMap<usize, Vec<u64>>,
    bounds: &BTreeMap<usize, (usize, usize)>,
    joins: &[(usize, &str, u64, usize, usize)],
) {
    let (prefix, ends) = index(source);
    for result in ends.results.values() {
        let test = prefix + result.test;
        let Some(legs) = paths.get(&test) else {
            continue;
        };
        let token = source.test_token(&result.token);
        let mut due = recipients(source, headers, token, test, legs);
        // A test without bindings has its own accounting.
        if due.is_empty() {
            continue;
        }
        // A new destination may supply only a lower ring. A
        // private if-let subject supplies only an upper one.
        let mut lower = joins.iter().filter(|j| j.0 == test).map(|j| j.3);
        let bottom = lower.next().expect("missing join for a pattern");
        assert!(lower.all(|y| y == bottom));
        let mut top = bounds.get(&test).map(|p| p.0);
        let mut first = bottom;
        let all = legs.iter().fold(0, |m, b| m | b);
        let owner = columns
            .iter()
            .find_map(|(&id, c)| (c.test == test).then_some(id));
        if let Some(s) = owner {
            let c = columns.remove(s).unwrap();
            if let Some((_, y)) = c.ring {
                assert_eq!(*top.get_or_insert(y), y)
            }
            c.verify(
                legs,
                all,
                top.expect("missing split for a result with a drop"),
                bottom,
            );
        }
        let mut sign = None;
        for m in group.children().filter(|m| m.has_attribute("data-rv-kind")) {
            let kind = m.attribute("data-rv-kind").unwrap();
            match kind {
                "fn" | "build" => {
                    let d = caption(m, source);
                    for i in &d.items {
                        if !i.text.ends_with(" is read here.")
                            || !matches!(i.fact["At"][2].as_str(), Some("Build" | "Call"))
                        {
                            continue;
                        }
                        if d.pieces[*i.pieces.last().unwrap() - 1] != [token] {
                            continue;
                        }
                        assert_eq!(kind == "fn", i.fact["At"][2] == "Call");
                        let start = source.bytes(d.pieces[i.pieces[0] - 1][0]).start;
                        assert!(test <= start && start <= result.name.start + prefix);
                        assert_eq!(mask(m, "data-rv-ways"), all);
                        assert!(sign.replace(positions::center(m, kind)).is_none());
                    }
                }
                "dot" | "arrow" => {
                    let d = caption(m, source);
                    let i = &d.items[0];
                    if !matches!(i.fact["At"][2].as_str(), Some("Read" | "Borrow"))
                        || i.pieces.len() < 2
                        || d.pieces[i.pieces[0] - 1] != [token]
                    {
                        continue;
                    }
                    let to = m
                        .attribute("data-rv-to")
                        .or_else(|| m.attribute("data-rv-var"))
                        .unwrap();
                    if owner == Some(to) {
                        continue;
                    }
                    let dest = d.pieces[i.pieces[1] - 1][0];
                    assert_eq!(source.result_input(dest), Some(token));
                    if kind == "arrow" {
                        assert!(owner.is_some() && m.attribute("data-rv-var") == owner);
                    } else if owner.is_some() {
                        continue;
                    }
                    let (name, reference, mutable, ways) =
                        due.remove(to).expect("extra result binding");
                    assert_eq!(name, dest);
                    assert_eq!(mask(m, "data-rv-ways"), ways);
                    let y = positions::center(m, kind);
                    assert!(y < bottom);
                    first = first.min(y);
                    if reference {
                        assert_eq!(i.fact["At"][2], "Borrow");
                        assert!(i.text.ends_with(if mutable {
                            " mutably."
                        } else {
                            " immutably."
                        }));
                    } else {
                        assert_eq!(i.fact["At"][2], "Read");
                        assert!(i.text.ends_with(&format!(" into {}.", headers[to].1)));
                    }
                }
                _ => {}
            }
        }
        assert_eq!(sign.is_some(), owner.is_none());
        if let Some(y) = sign {
            assert!(y < top.unwrap_or(first))
        }
        if let Some(y) = top {
            assert!(y < first)
        }
        assert!(due.is_empty(), "missing result bindings {due:?}");
    }
    assert!(columns.is_empty(), "column outside a pattern test");
}
