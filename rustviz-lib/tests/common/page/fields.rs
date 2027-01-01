//! Work out the spelling to insert from the page. In particular a
//! subscript belongs to the heading, never to the expression being
//! tested. An entire family shares the same declaration token.
use super::*;

type Token = [usize; 3];

pub(super) struct Field<'a> {
    pub root: &'a str,
    pub name: &'a str,
    pub base: Token,
    pub member: Vec<Token>,
}

pub(super) struct Places<'a> {
    pub fields: BTreeMap<&'a str, Field<'a>>,
    declarations: BTreeMap<Token, &'a str>,
    pointees: BTreeMap<Token, String>,
    pub pointers: BTreeSet<&'a str>,
    pub selected: BTreeMap<Token, (Vec<Token>, String)>,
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
        let mut roots = BTreeMap::new();
        let mut pointers = BTreeSet::new();
        let mut pointees = BTreeMap::new();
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
                let &[base] = &base[..] else {
                    panic!("split token")
                };
                same(&source.token(base), &source.token(decl));
                source.selectors(base, key, member);
                assert!(fields
                    .insert(
                        slot,
                        Field {
                            root,
                            name: member,
                            base,
                            member: key.clone()
                        }
                    )
                    .is_none());
            } else {
                assert_eq!(caption.pieces.len(), 1);
                assert!(roots.insert(slot, (name, decl)).is_none());
                if let Some(ty) = caption.items[0].text.strip_prefix(&format!("{name}: &")) {
                    let pointee = ty.split_once(", which can be ").unwrap().0;
                    let pointee = pointee.strip_prefix("mut ").unwrap_or(pointee);
                    assert!(pointers.insert(slot));
                    assert!(pointees.insert(decl, pointee.to_owned()).is_none());
                }
                owner = Some((slot, name, decl));
            }
        }
        assert_eq!(frames, groups);
        let mut selected = BTreeMap::new();
        // Shafts precede the dots. An arrival can repeat the transfer
        // sentence, but it need not repeat its numbering. An earlier
        // drop at that dot can have claimed the first two numbers.
        let mut arrivals = BTreeMap::new();
        for mark in group
            .children()
            .filter(|m| matches!(m.attribute("data-rv-kind"), Some("arrow" | "dot")))
        {
            let first = mark.attribute("data-rv-var").unwrap();
            let last = mark.attribute("data-rv-to");
            let labels = labels(mark, last == Some(first));
            let ends = [
                (Some(first), mark.attribute("data-rv-label")),
                (last, mark.attribute("data-rv-to-label")),
            ];
            let has_field = labels != [None, None]
                || ends
                    .iter()
                    .any(|(slot, _)| slot.is_some_and(|s| fields.contains_key(s)));
            if !has_field && (last.is_some() || arrivals.is_empty()) {
                continue;
            }
            let evidence = caption(mark, source);
            let mut received = false;
            if last.is_none() {
                for (i, sentence) in evidence.items.iter().enumerate() {
                    if let Some(id) = sentence.fact["Event"].as_u64() {
                        if let Some(pair) = arrivals.remove(&(first, id)) {
                            assert_eq!(selection(&evidence, sentence, true), pair);
                            received |= i == 0;
                        }
                    }
                }
            }
            if !has_field {
                continue;
            }
            let item = &evidence.items[0];
            if item.fact["Release"].is_number() {
                // A separate end may have a label on a dot or an
                // arrow. The issuing operand must be linked again.
                for label in labels.into_iter().flatten() {
                    assert!(
                        item.text.contains(&format!("borrow of {label} ends here"))
                            || item.text.contains(&format!(
                                " borrows {label} mutably for the call. That borrow ends when "
                            )),
                        "{}",
                        item.text
                    );
                    assert!(selected.iter().any(|(token, (field, place))| place == label
                        && evidence.pieces.contains(&vec![*token])
                        && evidence.pieces.contains(field)));
                }
                continue;
            }
            let event = item.fact["Event"].as_u64();
            assert!(event.is_some() || item.fact["Direct"].is_array());
            if last.is_some() {
                assert!(matches!(
                    mark.attribute("data-rv-event"),
                    Some("move" | "copy" | "borrow")
                ));
            }
            for (side, ((slot, name), printed)) in ends.into_iter().zip(labels).enumerate() {
                let Some(slot) = slot else {
                    assert!(printed.is_none());
                    continue;
                };
                let name = name.unwrap();
                let (parent, subject) = match (fields.get(slot), printed) {
                    (Some(_), Some(_)) => panic!("field has both a column and a label"),
                    (Some(part), None) => (part.root, name),
                    (None, Some(label)) => (slot, label),
                    (None, None) => continue,
                };
                // The input names its selection first. The receiving
                // field comes last, even when the supplier is a call,
                // a constructor, or another selection on this column.
                let receiving = side == 1
                    || received
                    || (last.is_none() && item.text.starts_with("The copy read through "));
                let (root, suffix) = subject.split_once('.').unwrap();
                let (title, decl) = roots[parent];
                assert_eq!(root, title);
                if printed.is_some() {
                    assert_eq!(name, root);
                }
                let (base, field) = selection(&evidence, item, receiving);
                if side == 1 {
                    assert!(arrivals
                        .insert((slot, event.unwrap()), (base, field.clone()))
                        .is_none());
                }
                same(&source.token(base), &source.token(decl));
                let token = source.selectors(base, &field, suffix);
                let written = format!("{root}.{token}");
                if printed.is_some() {
                    assert_eq!(written, subject);
                }
                if mark.attribute("data-rv-event") == Some("borrow") {
                    assert!(!receiving);
                    let shaft = mark
                        .children()
                        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
                        .unwrap();
                    match shaft.attribute("stroke-width") {
                        Some("2") => assert!(item.text.contains(&format!(" borrows {written} immutably"))),
                        Some("4") => assert!(
                            item.text.contains(&format!(" borrows {written} mutably"))
                            || item.text.contains(&format!(" reserves a mutable borrow of {written}."))
                            || item.text.contains(&format!("{written} is borrowed mutably, and "))
                            || item.text.contains(&format!(" receives an immutable reference. {written} is borrowed mutably")),
                            "{}", item.text),
                        _ => panic!("unknown field loan width"),
                    }
                    if item.text.starts_with("println!") || item.text.starts_with("format!") {
                        assert!(item
                            .text
                            .contains(&format!(" borrows {written} immutably until it returns.")));
                    }
                }
                if let Some(old) = selected.insert(base, (field.clone(), subject.to_owned())) {
                    assert_eq!(old, (field, subject.to_owned()));
                }
            }
        }
        assert!(arrivals.is_empty(), "missing field receipt {arrivals:?}");
        let declarations = roots.values().map(|&(name, token)| (token, name)).collect();
        Self {
            fields,
            selected,
            declarations,
            pointers,
            pointees,
        }
    }

    pub fn referent(&self, details: &Details, sentence: &str) {
        // Reconstruct the entire path, including each selection
        // reached through a new pointer and each declaration number.
        if details.pieces.len() <= 2 {
            return;
        }
        let links = &details.pieces;
        let (who, what) = sentence.split_once("reference to ").unwrap();
        let what = if let Some(label) = who.strip_suffix(" is a mutable ") {
            what.strip_suffix(&format!(". You can read or write through {label}."))
                .unwrap()
        } else {
            assert!(who.ends_with(" is an immutable "));
            what.strip_suffix('.').unwrap()
        };
        let root = self.declarations[&links[1][0]];
        let mut path = links[2..].chunks_exact(2);
        let mut route = Vec::new();
        for leg in &mut path {
            let (key, place) = &self.selected[&leg[0][0]];
            assert_eq!(leg[1], *key);
            route.push(place.split_once('.').unwrap());
        }
        assert!(path.remainder().is_empty());
        // A pointer from the caller can have moved before the
        // first selection. Check the type of the final reference
        // against its heading in place of a fictitious path.
        if self.pointees.contains_key(&links[1][0]) && route[0].0 != root {
            let ty = &self.pointees[&links[0][0]];
            let expected = match ty.as_str() {
                "()" => "unit value",
                "str" => "string slice",
                t => t,
            };
            let (article, noun) = what.split_once(' ').unwrap();
            assert!(matches!(article, "a" | "an"));
            assert_eq!(noun, expected);
        } else {
            let mut names = what.split('.');
            assert_eq!(names.next(), Some(root));
            for member in route.iter().flat_map(|(_, s)| s.split('.')) {
                same(names.next().unwrap(), member);
            }
            assert!(names.next().is_none());
        }
    }

    pub fn base(&self, from: &'a str) -> &'a str {
        self.fields.get(from).map_or(from, |f| f.root)
    }

    // Which columns have this operation as a possible obstacle?
    // Include a sibling only for a borrow of the whole.
    pub fn affected(&self, from: &'a str) -> Vec<&'a str> {
        let root = self.base(from);
        let mut result = vec![root];
        for (&key, other) in &self.fields {
            if other.root == root
                && self.fields.get(from).is_none_or(|field| {
                    field
                        .name
                        .split('.')
                        .zip(other.name.split('.'))
                        .all(|(x, y)| x == y)
                })
            {
                result.push(key);
            }
        }
        result
    }

    pub fn lost(&self, source: &Source<'_>, pieces: &[Vec<Token>], sentence: &str) -> Bytes {
        let [base, rest @ ..] = pieces else {
            panic!("no conflict")
        };
        let mut lost = source.bytes(base[0]);
        if let Some((field, subject)) = self.selected.get(&base[0]) {
            let (root, suffix) = subject.split_once('.').unwrap();
            let subject = format!("{root}.{}", source.selectors(base[0], field, suffix));
            if let [member, path] = rest {
                // For an activation the hover also links the method.
                // rustc reports the call, not a use on the last row.
                assert_eq!(member, field);
                let [method] = path[..] else {
                    panic!("split method name")
                };
                assert!(*field.last().unwrap() < method);
                let name = source.token(method);
                assert!(
                    sentence.contains(&format!("{subject} was borrowed mutably on L{}", method[0]))
                        || (sentence
                            .contains(&format!("{subject} was borrowed mutably once {name}"))
                            && sentence.contains("’s arguments were ready, on L")),
                    "{sentence}"
                );
                return source.bytes(method);
            }
            assert_eq!(rest, std::slice::from_ref(field));
            assert!(
                sentence.contains(&format!(
                    "{subject} was borrowed immutably on L{}",
                    base[0][0]
                )) || sentence.contains(&format!(
                    "{subject} was borrowed mutably on L{}",
                    base[0][0]
                )) || sentence.contains(&format!("{subject} was read on L"))
                    || sentence.contains(&format!("{subject} moved on L"))
                    || sentence.contains(&format!("{subject} was reassigned on L"))
                    || sentence.contains(&format!("{subject} was updated on L")),
                "{sentence}"
            );
            lost.end = source.bytes(*field.last().unwrap()).end;
        } else {
            assert!(rest.is_empty());
        }
        lost
    }
}

// A name beside the sender inherits the shaft's ink. A name
// beside the recipient carries its own. A loop has one side,
// with one spelling for equal selections or two in transfer order.
fn labels<'a>(mark: Node<'a, '_>, same_column: bool) -> [Option<&'a str>; 2] {
    let mut result = [None, None];
    for t in mark.children().filter(|t| t.has_tag_name("text")) {
        let s = t.text().unwrap();
        let at_end = t.attribute("style").unwrap_or("").contains("--ink:");
        if same_column {
            assert_eq!(result, [None, None]);
            assert!(!at_end);
            let (start, end) = s.split_once(" to ").unwrap_or((s, s));
            result = [Some(start), Some(end)];
        } else {
            assert!(result[usize::from(at_end)].replace(s).is_none());
        }
    }
    result
}

impl Source<'_> {
    pub(super) fn selectors(&self, base: Token, chain: &[Token], suffix: &str) -> String {
        let mut last = self.bytes(base);
        let mut expected = suffix.split('.');
        let mut names = Vec::new();
        for &part in chain {
            let next = self.bytes(part);
            assert!(self.text[last.end..next.start].contains('.'));
            let word = self.token(part);
            same(&word, expected.next().unwrap());
            names.push(word);
            last = next;
        }
        assert!(expected.next().is_none());
        names.join(".")
    }
}

fn selection(evidence: &Details, item: &Item, receiving: bool) -> (Token, Vec<Token>) {
    let keys = &item.pieces;
    assert!(keys.len() >= 2);
    let piece = |at: usize| &evidence.pieces[keys[at] - 1];
    // A declaration of the object behind either operand can
    // follow the two selections. Read the first pair on the left
    // of the supplier, before looking at those extra witnesses.
    let i = if receiving {
        (1..keys.len() - 1)
            .find(|&i| {
                piece(i).len() == 1
                    && piece(i)[0] < piece(i + 1)[0]
                    && *piece(i + 1).last().unwrap() < piece(0)[0]
            })
            .unwrap_or_else(|| panic!("missing target in {}", item.text))
    } else {
        0
    };
    let [base] = piece(i)[..] else {
        panic!("split base")
    };
    let pair = (base, piece(i + 1).clone());
    if receiving {
        // A destination is written before its supplier, even though
        // it receives the value only after that expression finishes.
        assert!(
            i > 0 && *pair.1.last().unwrap() < piece(0)[0],
            "{}",
            item.text
        );
    }
    pair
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
