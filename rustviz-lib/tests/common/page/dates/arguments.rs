//! Read required positions of unambiguous local function calls
//! from the source alone. Compare the full marked expressions.
use super::*;

#[derive(Default)]
pub(super) struct Arguments {
    declarations: BTreeMap<String, Option<Vec<usize>>>,
    calls: BTreeMap<Extent, Vec<Bytes>>,
}

fn name(lifetime: &syn::Lifetime) -> String {
    lifetime.ident.to_string()
}

fn required(sig: &syn::Signature) -> Option<Vec<usize>> {
    let syn::ReturnType::Type(_, ty) = &sig.output else {
        return None;
    };
    let syn::Type::Reference(output) = &**ty else {
        return None;
    };
    let mut references = Vec::new();
    for (position, input) in sig.inputs.iter().enumerate() {
        let syn::FnArg::Typed(arg) = input else {
            return None;
        };
        if let syn::Type::Reference(ty) = &*arg.ty {
            references.push((position, ty.lifetime.as_ref().map(name)));
        }
    }
    let mut bounds = Vec::new();
    for v in sig.generics.lifetimes() {
        bounds.extend(v.bounds.iter().map(|to| (name(&v.lifetime), name(to))));
    }
    for predicate in sig
        .generics
        .where_clause
        .iter()
        .flat_map(|clause| &clause.predicates)
    {
        let syn::WherePredicate::Lifetime(v) = predicate else {
            return None;
        };
        bounds.extend(v.bounds.iter().map(|to| (name(&v.lifetime), name(to))));
    }
    let mut output = output.lifetime.as_ref().map(name);
    if output.as_deref().is_none_or(|s| s == "_") {
        let [(_, from)] = &references[..] else {
            return None;
        };
        output = from.clone();
    }
    let closure = |start: Option<String>| {
        let mut names = BTreeSet::from([start]);
        loop {
            let before = names.len();
            for (from, to) in &bounds {
                if names.contains(&Some(to.clone())) {
                    names.insert(Some(from.clone()));
                }
            }
            if names.len() == before {
                return names;
            }
        }
    };
    let tied = closure(output);
    let permanent = closure(Some("static".to_owned()));
    Some(
        references
            .into_iter()
            .filter_map(|(i, n)| (tied.contains(&n) && !permanent.contains(&n)).then_some(i))
            .collect(),
    )
}

impl Arguments {
    pub(super) fn declarations(&mut self, file: &syn::File) {
        struct Definitions<'a>(&'a mut BTreeMap<String, Option<Vec<usize>>>);
        impl Visit<'_> for Definitions<'_> {
            fn visit_item_fn(&mut self, f: &syn::ItemFn) {
                self.0
                    .entry(f.sig.ident.to_string())
                    .and_modify(|positions| *positions = None)
                    .or_insert_with(|| required(&f.sig));
                syn::visit::visit_item_fn(self, f);
            }
        }
        Definitions(&mut self.declarations).visit_file(file);
    }

    pub(super) fn call(&mut self, c: &syn::ExprCall) {
        let Expr::Path(path) = ungroup(&c.func) else {
            return;
        };
        let Some(id) = path.path.get_ident() else {
            return;
        };
        let Some(Some(positions)) = self.declarations.get(&id.to_string()) else {
            return;
        };
        let at = id.span().byte_range();
        let arguments = positions
            .iter()
            .map(|&i| c.args[i].span().byte_range())
            .collect();
        self.calls.insert((at.start, at.end), arguments);
    }
}

pub(in super::super) fn check(
    source: &Source<'_>,
    path: &[[usize; 3]],
    arguments: &[Vec<[usize; 3]>],
) {
    let (offset, index) = index(source);
    let bytes = |p: &[[usize; 3]]| {
        source.bytes(p[0]).start - offset..source.bytes(*p.last().unwrap()).end - offset
    };
    let call = bytes(path);
    if let Some(want) = index.arguments.calls.get(&(call.start, call.end)) {
        assert!(
            arguments.iter().map(|a| bytes(a)).eq(want.iter().cloned()),
            "wrong required positions in {}",
            &source.text[call.start + offset..call.end + offset]
        );
    }
}
