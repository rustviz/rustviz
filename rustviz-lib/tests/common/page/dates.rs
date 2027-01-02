//! Read citations in the two printed panels. Neither the date of
//! a transfer dot nor the first row in a diagnostic defines an end.
use super::*;
use syn::{spanned::Spanned, visit::Visit, Expr};

#[derive(Default)]
pub(super) struct Ends {
    operations: BTreeMap<usize, usize>,
    assignments: BTreeMap<usize, usize>,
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

impl Ends {
    fn add(&mut self, token: impl Spanned, value: impl Spanned) {
        self.operations
            .insert(token.span().byte_range().start, value.span().end().line);
    }

    fn write(&mut self, left: &Expr, right: &Expr) {
        let place = operand(left);
        self.add(place, right);
        self.assignments
            .insert(place.span().byte_range().start, right.span().end().line);
    }
}

impl<'a> Visit<'a> for Ends {
    fn visit_expr(&mut self, e: &'a Expr) {
        // A write includes the complete right operand. Record it
        // after visiting the dereference on the left.
        syn::visit::visit_expr(self, e);
        match e {
            Expr::Assign(a) => self.write(&a.left, &a.right),
            Expr::Binary(b)
                if matches!(
                    b.op,
                    syn::BinOp::AddAssign(_)
                        | syn::BinOp::SubAssign(_)
                        | syn::BinOp::MulAssign(_)
                        | syn::BinOp::DivAssign(_)
                        | syn::BinOp::RemAssign(_)
                ) =>
            {
                self.write(&b.left, &b.right)
            }
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.add(operand(e), &u.expr),
            Expr::Call(c) => self.add(operand(&c.func), e),
            Expr::MethodCall(m) => self.add(&m.method, e),
            _ => {}
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.add(&m.path, m);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        syn::visit::visit_local(self, l);
        let pat = match &l.pat {
            syn::Pat::Type(t) => &*t.pat,
            other => other,
        };
        if let (syn::Pat::Ident(id), Some(init)) = (pat, &l.init) {
            self.add(&id.ident, &init.expr);
        }
    }
}

fn index<'a>(source: &'a Source<'_>) -> &'a (usize, Ends) {
    source.ends.get_or_init(|| {
        let file = syn::parse_file(source.text).unwrap();
        let mut ends = Ends::default();
        ends.visit_file(&file);
        (file.shebang.as_deref().map_or(0, str::len), ends)
    })
}

// The two column dots can share a link to the target even when a
// loan ends between them. The last linked dot must be the receipt.
// A triangle for a replaced value must itself stand at that date.
pub(super) fn writes(group: Node<'_, '_>, source: &Source<'_>) {
    let (prefix, ends) = index(source);
    let mut receipts = BTreeMap::new();
    for dot in group
        .children()
        .filter(|d| d.attribute("data-rv-kind") == Some("dot"))
    {
        let d = caption(dot, source);
        let row = number(dot, "data-rv-line");
        for i in d.items.iter().filter(|i| i.fact["Event"].is_number()) {
            for &link in &i.pieces {
                let at = d.pieces[link - 1][0];
                let key = source.bytes(at).start - prefix;
                if let Some(&last) = ends.assignments.get(&key) {
                    if dot.has_attribute("data-rv-drop") {
                        assert_eq!(row, last, "replacement at {at:?}");
                    }
                    let seen = receipts.entry(at).or_insert((row, last));
                    seen.0 = seen.0.max(row);
                }
            }
        }
    }
    for (at, (row, last)) in receipts {
        assert_eq!(row, last, "write at {at:?}");
    }
}

fn end(source: &Source<'_>, at: [usize; 3]) -> usize {
    let (prefix, ends) = index(source);
    ends.operations
        .get(&(source.bytes(at).start - prefix))
        .copied()
        .unwrap_or(at[0])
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

pub(super) fn inspect(mark: Node<'_, '_>, source: &Source<'_>, d: &Details) -> Option<Bytes> {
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
        let links: Vec<_> = i.pieces.iter().map(|&p| d.pieces[p - 1][0]).collect();
        let name = mark.attribute("data-rv-label").unwrap();
        let expected = if text.contains(" would make the ") {
            let (_, conflict) = text.split_once(" conflict with the ").unwrap();
            let last = if conflict.starts_with("call on L") {
                end(source, links[3])
            } else {
                links[3][0]
            };
            assert_eq!(number_in(conflict), Some(last), "{text}");
            links[2][0]
        } else if text.contains(" no longer restricts ") {
            links[1][0]
        } else if text.contains(" ends on L") {
            // Repeated borrowers can have a shared final call. Its
            // link occurs only once among the participating holders.
            links[1..].iter().map(|&at| end(source, at)).max().unwrap()
        } else if text.contains(" used after L") {
            assert_eq!(number(mark, "data-rv-line"), line, "{text}");
            end(source, links[0])
        } else if i.fact.get("End").is_some() || text.starts_with(&format!("{name} moved ")) {
            if i.fact.get("Between").is_some() {
                links[1][0]
            } else {
                transfer = Some(moved(mark, source, line));
                continue;
            }
        } else if i.fact.get("Event").is_some() || text.contains(" is dropped on L") {
            links[0][0]
        } else if text.contains("’s arguments were ready")
            || text.contains("’s arguments are ready")
        {
            end(source, *links.last().unwrap())
        } else {
            // Conflicting place, end of scope or declaration ';'.
            links.last().unwrap()[0]
        };
        assert_eq!(line, expected, "{text} {links:?}");
    }
    transfer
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
