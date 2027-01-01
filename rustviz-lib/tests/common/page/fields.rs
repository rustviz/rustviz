//! Work out the spelling to insert from the page. In particular a
//! subscript belongs to the heading, never to the expression being
//! tested. An entire family shares the same declaration token.
use super::*;

type Token = [usize; 3];

pub(super) struct Field<'a> {
    pub root: &'a str,
    pub name: &'a str,
    pub base: Token,
    pub member: Token,
}

pub(super) struct Places<'a> {
    pub fields: BTreeMap<&'a str, Field<'a>>,
    pub selected: BTreeMap<Token, (Token, String)>,
}

impl<'a> Places<'a> {
    pub fn read(group: Node<'a, '_>, source: &Source<'_>) -> Self {
        let mut fields = BTreeMap::new();
        let mut frames = BTreeSet::new();
        let mut groups = BTreeSet::new();
        for frame in group
            .children()
            .filter(|n| n.has_attribute("data-rv-family"))
        {
            assert!(frame.has_tag_name("rect"));
            let brace = frame.next_sibling_element().unwrap();
            assert!(brace.has_tag_name("path"));
            for n in [frame, brace] {
                assert_eq!(n.attribute("pointer-events"), Some("none"));
                assert!(!n.has_attribute("data-rv-id"));
            }
            assert!(frames.insert(frame.attribute("data-rv-family").unwrap()));
        }
        let mut owner = None;
        for h in group
            .children()
            .filter(|m| m.attribute("data-rv-kind") == Some("header"))
        {
            let name = h.attribute("data-rv-label").unwrap();
            let slot = h.attribute("data-rv-var").unwrap();
            let caption = caption(h, source);
            let [decl] = caption.pieces[0][..] else {
                panic!("invalid declaration")
            };
            if let Some((prefix, member)) = name.split_once('.') {
                let (root, title, at) = owner.expect("field without a parent");
                assert_eq!((prefix, decl), (title, at));
                assert!(frames.contains(root));
                groups.insert(root);
                let [base, key] = &caption.pieces[1..] else {
                    panic!("missing heading links")
                };
                let (&[base], &[key]) = (&base[..], &key[..]) else {
                    panic!("split token")
                };
                same(&source.token(base), &source.token(decl));
                same(&source.token(key), member);
                assert!(fields
                    .insert(
                        slot,
                        Field {
                            root,
                            name: member,
                            base,
                            member: key
                        }
                    )
                    .is_none());
            } else {
                assert_eq!(caption.pieces.len(), 1);
                owner = Some((slot, name, decl));
            }
        }
        assert_eq!(frames, groups);
        let mut selected = BTreeMap::new();
        for mark in group
            .children()
            .filter(|m| matches!(m.attribute("data-rv-kind"), Some("arrow" | "dot")))
        {
            let first = mark.attribute("data-rv-var").unwrap();
            let name = mark.attribute("data-rv-label").unwrap();
            let printed = mark
                .children()
                .find(|t| t.has_tag_name("text"))
                .and_then(|t| t.text());
            let arrow = mark.attribute("data-rv-kind") == Some("arrow");
            let transfer = matches!(
                mark.attribute("data-rv-event"),
                Some("move" | "copy" | "borrow")
            );
            let Some(subject) = printed
                .or_else(|| ((!arrow || transfer) && fields.contains_key(first)).then_some(name))
            else {
                continue;
            };
            let evidence = caption(mark, source);
            let item = &evidence.items[0];
            if item.fact["Release"].is_number() {
                // A separate end may have a label on a dot or an
                // arrow. The issuing operand must be linked again.
                if let Some(label) = printed {
                    assert!(item.text.contains(&format!("borrow of {label} ends here")));
                    assert!(selected.iter().any(|(token, (field, place))| place == label
                        && evidence.pieces.contains(&vec![*token])
                        && evidence.pieces.contains(&vec![*field])));
                }
                continue;
            }
            assert!(item.fact["Event"].is_number() || item.fact["Direct"].is_array());
            assert!(!arrow || transfer);
            let [base] = evidence.pieces[0][..] else {
                panic!("missing source token")
            };
            let [field] = evidence.pieces[1][..] else {
                panic!("missing field name")
            };
            let (root, suffix) = subject.split_once('.').unwrap();
            if printed.is_some() {
                assert_eq!(name, root);
            }
            let token = source.token(field);
            same(&token, suffix);
            let written = format!("{root}.{token}");
            if printed.is_some() {
                assert_eq!(written, subject);
            }
            let a = source.bytes(base);
            let b = source.bytes(field);
            assert!(source.text[a.end..b.start].contains('.'));
            assert!(item.pieces.contains(&1) && item.pieces.contains(&2));
            if mark.attribute("data-rv-event") == Some("borrow") {
                assert!(item.text.contains(&format!(" borrows {written} immutably")));
                if item.text.starts_with("println!") || item.text.starts_with("format!") {
                    assert!(item
                        .text
                        .contains(&format!(" borrows {written} immutably until it returns.")));
                }
            }
            if let Some(old) = selected.insert(base, (field, subject.to_owned())) {
                assert_eq!(old, (field, subject.to_owned()));
            }
        }
        Self { fields, selected }
    }

    // Which columns have this operation as a possible obstacle?
    // Include a sibling only for a borrow of the whole.
    pub fn affected(&self, from: &'a str) -> Vec<&'a str> {
        let mut result = vec![from];
        if let Some(field) = self.fields.get(from) {
            result.push(field.root);
        } else {
            result.extend(
                self.fields
                    .iter()
                    .filter_map(|(&s, f)| (f.root == from).then_some(s)),
            );
        }
        result
    }

    pub fn lost(&self, source: &Source<'_>, pieces: &[Vec<Token>], sentence: &str) -> Bytes {
        let [base, rest @ ..] = pieces else {
            panic!("no conflict")
        };
        let mut lost = source.bytes(base[0]);
        if let Some((field, subject)) = self.selected.get(&base[0]) {
            assert_eq!(rest, &[vec![*field]]);
            let (root, _) = subject.split_once('.').unwrap();
            let subject = format!("{root}.{}", source.token(*field));
            assert!(
                sentence.contains(&format!(
                    "{subject} was borrowed immutably on L{}",
                    base[0][0]
                )) || sentence.contains(&format!("{subject} was read on L"))
                    || sentence.contains(&format!("{subject} moved on L")),
                "{sentence}"
            );
            lost.end = source.bytes(*field).end;
        } else {
            assert!(rest.is_empty());
        }
        lost
    }
}

pub(super) fn same(given: &str, declared: &str) {
    let bare = |name: &str| name.trim_start_matches("r#").to_owned();
    if bare(given) == bare(declared) {
        return;
    }
    // A decomposed occurrence can name the very same field. Ask
    // rustc to resolve that pair, not the test runner's Unicode table.
    let src = format!("struct S {{ {declared}: u8 }} fn check(s:S)->u8{{s.{given}}}");
    assert!(
        diagnostics(&src).unwrap().is_empty(),
        "{given} vs {declared}"
    );
}
