//! Read the supplying arms of a list from source. Two copies of the
//! same literal belong to different visits, even on a single row.
use super::*;

pub(super) struct Input {
    position: String,
    tails: Vec<Bytes>,
}

fn block(b: &syn::Block, leaves: &mut Vec<Bytes>) {
    if let Some(syn::Stmt::Expr(value, None)) = b.stmts.last() {
        supplied_by(value, leaves);
    }
}

fn supplied_by(value: &Expr, leaves: &mut Vec<Bytes>) {
    match ungroup(value) {
        Expr::If(i) => {
            block(&i.then_branch, leaves);
            if let Some((_, other)) = &i.else_branch {
                supplied_by(other, leaves);
            }
        }
        Expr::Match(m) => {
            for a in &m.arms {
                supplied_by(&a.body, leaves);
            }
        }
        Expr::Block(b) => block(&b.block, leaves),
        // A calculation supplies its whole value, including && and ||.
        v => leaves.push(v.span().byte_range()),
    }
}

impl Ends {
    pub(super) fn chosen(&mut self, m: &syn::Macro, args: &[Expr], repetition: bool) {
        for (n, arg) in args.iter().enumerate() {
            if !matches!(ungroup(arg), Expr::If(_) | Expr::Match(_)) {
                continue;
            }
            let position = match (repetition, n) {
                (false, _) => format!("(element {n})."),
                (true, 0) => "(value to repeat).".into(),
                (true, _) => "(length).".into(),
            };
            let mut tails = Vec::new();
            supplied_by(arg, &mut tails);
            self.selected
                .entry(head(m))
                .or_default()
                .push(Input { position, tails });
        }
    }
}

pub(in crate::common::page) fn check(
    group: Node<'_, '_>,
    source: &Source<'_>,
    f: &Function,
    arms: &loans::Arms,
) {
    let (prefix, ends) = index(source);
    if ends.selected.is_empty() {
        return;
    }
    let (&start, &end) = ends.blocks.range(f.heading.end - prefix..).next().unwrap();
    for (&head, fields) in ends.selected.range((start, 0)..(end, 0)) {
        let all = group
            .children()
            .filter(|m| m.has_attribute("data-rv-ways"))
            .fold(0, |set, m| set | mask(m, "data-rv-ways"));
        let required = arms.reaching(head.0 + prefix, all);
        let mut complete = None;
        let mut paid = BTreeMap::new();
        for m in group
            .children()
            .filter(|m| m.attribute("data-rv-kind") == Some("build"))
        {
            let d = caption(m, source);
            let link = |i: usize| extent(source, *prefix, &d.pieces[i - 1]);
            let label = m.attribute("data-rv-label").unwrap();
            let ways = mask(m, "data-rv-ways");
            // Both ends of an arrow between diamonds name the
            // transfer. Only the sending end also gives a type.
            if let Some(done) = d
                .items
                .iter()
                .find(|item| item.fact["ResultType"].is_number())
            {
                if link(done.pieces[0]) == head {
                    assert!(complete.replace((label, ways)).is_none());
                }
                continue;
            }
            for item in &d.items {
                let from = link(item.pieces[0]);
                if from == head || !item.pieces.iter().skip(1).any(|&i| link(i) == head) {
                    continue;
                }
                if let Some(field) = fields
                    .iter()
                    .find(|field| item.text.contains(&field.position))
                {
                    let leaf = field
                        .tails
                        .iter()
                        .find(|tail| tail.start <= from.0 && from.1 <= tail.end)
                        .expect("input supplied at the wrong position");
                    assert!(item.text.contains(label));
                    assert!(paid.insert((leaf.start, leaf.end), (label, ways)).is_none());
                }
            }
        }
        let (which, domain) = complete.expect("a choice needs a separate list");
        assert_eq!(domain, required);
        for field in fields {
            let mut seen = 0;
            for tail in &field.tails {
                let ways = arms.reaching(tail.start + prefix, required);
                assert_eq!(seen & ways, 0);
                seen |= ways;
                assert_eq!(
                    paid.remove(&(tail.start, tail.end)),
                    Some((which, ways)),
                    "missing or misplaced supplier of {} in {}",
                    field.position,
                    f.name
                );
            }
            assert_eq!(seen, required);
        }
        assert!(paid.is_empty());
    }
}
