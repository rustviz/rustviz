//! Work out the spelling to insert from the page. In particular a
//! subscript belongs to the heading, never to the expression being
//! tested. An entire family shares the same declaration token.
use super::*;

type Token = [usize; 3];

// A variant projection is a description, never a dotted
// expression that an edit could use on the enum itself.
pub(super) fn split(label: &str) -> (&str, &str) {
    match label.split_once(' ') {
        Some((owner, field)) if field.starts_with('(') => (owner, field),
        _ => label.split_once('.').unwrap(),
    }
}
fn overlap(a: &str, b: &str) -> bool {
    a.split('.').zip(b.split('.')).all(|(x, y)| x == y)
}

fn append(root: &str, field: &str) -> String {
    let sep = if field.starts_with('(') { " " } else { "." };
    format!("{root}{sep}{field}")
}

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
    bases: BTreeMap<Token, Token>,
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
            if ["TestColumn", "ResultColumn"]
                .iter()
                .any(|key| caption.items[0].fact[*key].is_u64())
            {
                owner = None;
                continue;
            }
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
                let named = caption.items[0]
                    .text
                    .strip_prefix(&format!("{name}: &"))
                    .map(|t| t.split_once(", which can be ").unwrap().0);
                if let Some(pointee) = named {
                    let pointee = pointee.strip_prefix("mut ").unwrap_or(pointee);
                    assert!(pointers.insert(slot));
                    assert!(pointees.insert(decl, pointee.to_owned()).is_none());
                }
                owner = Some((slot, name, decl));
            }
        }
        assert_eq!(frames, groups);
        let mut selected = BTreeMap::new();
        let mut bases: BTreeMap<Token, Token> = BTreeMap::new();
        // Shafts precede the dots. An arrival can repeat the transfer
        // sentence, but it need not repeat its numbering. An earlier
        // drop at that dot can have claimed the first two numbers.
        let mut arrivals = BTreeMap::new();
        let occurrence = |item: &Item| {
            if let Some(a) = item.fact["At"].as_array() {
                assert_eq!(a.len(), 3);
                let (left, right, k) = (
                    a[0].as_u64().unwrap(),
                    a[1].as_u64().unwrap(),
                    a[2].as_str().unwrap(),
                );
                assert!(left < right && !k.is_empty());
                Some(("At", left, right, k.to_string()))
            } else {
                ["Event", "StoreAt"].into_iter().find_map(|key| {
                    item.fact[key]
                        .as_u64()
                        .map(|id| (key, id, id, String::new()))
                })
            }
        };
        // A field selected before dispatch can have only a dot,
        // painted after an arrow bringing its borrow back.
        let mut events: Vec<_> = group
            .children()
            .filter(|m| matches!(m.attribute("data-rv-kind"), Some("arrow" | "dot")))
            .collect();
        if !dates::index(source).1.subjects.is_empty() {
            events.sort_by_key(|m| {
                !(m.attribute("data-rv-kind") == Some("dot")
                    && source.address_read(&caption(*m, source)).is_some())
            });
        }
        for mark in events {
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
                    if let Some(id) = occurrence(sentence) {
                        if let Some(pair) = arrivals.remove(&(first, id)) {
                            assert_eq!(selection(source, &evidence, sentence, true), pair);
                            received |= i == 0;
                        }
                    }
                }
            }
            if !has_field {
                continue;
            }
            let item = &evidence.items[0];
            if item.fact["Release"].is_number()
                || item.fact["ReleaseAt"].is_array()
                || item.fact["ReleaseOn"].is_array()
            {
                // A separate end may have a label on a dot or an
                // arrow. The issuing operand must be linked again.
                for label in labels.into_iter().flatten() {
                    assert!(
                        item.text.contains(&format!("borrow of {label} ends here"))
                            || selected.iter().any(|(site, (key, name))| name == label
                                && evidence.pieces.contains(&vec![bases[site]])
                                && evidence.pieces.contains(key)
                                && {
                                    let issue = format!("borrow of {label} on L{}", bases[site][0]);
                                    item.text.contains(&format!("{issue} ends here"))
                                        || (item
                                            .text
                                            .contains(&format!("{issue} used for argument"))
                                            && item.text.contains(" ends here"))
                                })
                            || (item
                                .text
                                .contains(&format!("borrow of {label} used for argument"))
                                && item.text.contains(" ends here"))
                            || item.text.contains(&format!(
                                " borrows {label} mutably until it returns. After that, "
                            ))
                            || item.text.contains(&format!(
                                " borrows {label} mutably for the call. That borrow ends when "
                            )),
                        "{}",
                        item.text
                    );
                    assert!(selected.iter().any(|(token, (field, place))| place == label
                        && evidence.pieces.contains(&vec![bases[token]])
                        && evidence.pieces.contains(field)));
                }
                continue;
            }
            let event = occurrence(item);
            let prior = item.fact["Prior"].as_u64().is_some_and(|id| {
                assert!(last.is_none());
                assert_eq!(
                    source.bytes(evidence.pieces[item.pieces[0] - 1][0]).start,
                    id as usize
                );
                assert!(
                    evidence
                        .items
                        .iter()
                        .skip(1)
                        .any(|i| occurrence(i).is_some()
                            && item.pieces.iter().all(|p| i.pieces.contains(p))),
                    "missing replacement for {}",
                    item.text
                );
                true
            });
            assert!(
                event.is_some()
                    || prior
                    || item.fact["Direct"].is_array()
                    || item.fact["DirectAt"].is_number()
            );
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
                // A borrow can first select a product field, then
                // a variant in that field. The column names only
                // the first selection, the shaft names the second.
                if side == 0 && item.pieces.len() >= 3 && event.is_some() {
                    let token = |i: usize| evidence.pieces[item.pieces[i] - 1][0];
                    let root = token(0);
                    let n = token(1);
                    if source.borrowed_base(n) == Some(root) {
                        let operator = token(item.pieces.len() - 1);
                        assert_eq!(source.incoming(n), Some(source.bytes(operator)));
                        let (title, decl) = roots[fields.get(slot).map_or(slot, |part| part.root)];
                        same(&source.token(root), &source.token(decl));
                        let mut place = title.to_owned();
                        if item.pieces.len() == 4 {
                            for &m in &evidence.pieces[item.pieces[2] - 1] {
                                place = append(&place, &source.token(m));
                            }
                        } else {
                            assert_eq!(item.pieces.len(), 3)
                        }
                        assert!(name == place || name == title);
                        let written = printed.unwrap_or(name);
                        if written == place {
                            assert_eq!(printed.is_some(), name != place);
                        } else {
                            let (owner, part) = split(written);
                            assert_eq!(owner, place);
                            assert!(source.implicit(operator, &[n], part));
                            assert_eq!(*bases.entry(n).or_insert(operator), operator);
                            let path = (vec![n], written.to_owned());
                            if let Some(old) = selected.insert(n, path.clone()) {
                                assert_eq!(old, path)
                            }
                        }
                        if mark.attribute("data-rv-event") == Some("borrow") {
                            let shaft = mark
                                .children()
                                .find(|p| p.attribute("class") == Some("shaft arrow-shaft"))
                                .unwrap();
                            let mode = match number(shaft, "stroke-width") {
                                2 => "immutably",
                                4 => "mutably",
                                _ => panic!("bad borrow width"),
                            };
                            let recv = ends[1].1.unwrap();
                            let text = &item.text;
                            assert!(
                                text == &format!("{recv} borrows {written} {mode}.")
                                    || (written == title
                                        && text
                                            == &format!(
                                                "{recv} {mode} reborrows what {title} points to."
                                            )),
                                "{text}"
                            );
                        }
                        continue;
                    }
                }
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
                    || (last.is_none()
                        && (item.text.starts_with("The copy read through ")
                            || item.text.starts_with("The value from ")));
                let (root, suffix) = split(subject);
                let (title, decl) = roots[parent];
                assert_eq!(root, title);
                if printed.is_some() {
                    assert_eq!(name, root);
                }
                let (base, field) = selection(source, &evidence, item, receiving);
                if side == 1 {
                    assert!(arrivals
                        .insert((slot, event.clone().unwrap()), (base, field.clone()))
                        .is_none());
                }
                same(&source.token(base), &source.token(decl));
                let token = source.selectors(base, &field, suffix);
                let written = append(root, &token);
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
                        Some("2") if last == Some("caller") => {
                            assert!(item.text == format!("The caller receives an immutable reference to {written}.")
                                  || item.text == format!("The caller receives a slice of the String in {written}."),
                                  "{}", item.text);
                        }
                        Some("2") => assert!(item.text.contains(&format!(" borrows {written} immutably"))
                            || item.text.starts_with(&format!("{written} is borrowed immutably by {}.", ends[1].1.unwrap()))
                            || item.text.starts_with(&format!("{written} is borrowed immutably as a string slice by {}.", ends[1].1.unwrap())),
                            "{}", item.text),
                        Some("4") => assert!(
                            item.text.contains(&format!(" borrows {written} mutably"))
                            || item.text.contains(&format!(" reserves a mutable borrow of {written}."))
                            || item.text.starts_with(&format!("{written} is borrowed mutably by {}.", ends[1].1.unwrap()))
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
                let at = source.occurrence(base, field.first().copied());
                assert_eq!(*bases.entry(at).or_insert(base), base);
                if let Some(old) = selected.insert(at, (field.clone(), subject.to_owned())) {
                    assert_eq!(old, (field, subject.to_owned()));
                }
            }
        }
        assert!(arrivals.is_empty(), "missing field receipt {arrivals:?}");
        let declarations = roots.values().map(|&(name, token)| (token, name)).collect();
        Self {
            fields,
            selected,
            bases,
            declarations,
            pointers,
            pointees,
        }
    }

    pub fn origin(&self, key: &Token) -> Token {
        self.bases.get(key).copied().unwrap_or(*key)
    }
    pub fn referent(
        &self,
        source: &Source<'_>,
        details: &Details,
        sentence: &str,
        addresses: &BTreeSet<(Token, Vec<Token>)>,
    ) {
        let links = &details.pieces;
        let (who, what) = sentence.split_once("reference to ").unwrap();
        let what = if let Some(label) = who.strip_suffix(" is a mutable ") {
            what.strip_suffix(&format!(". You can read or write through {label}."))
                .unwrap()
        } else {
            assert!(who.ends_with(" is an immutable "));
            what.strip_suffix('.').unwrap()
        };
        // Two choices may lead to the same address by different
        // routes. Each visit supplies its own chain of selectors.
        // A shared link need occur only once in the final caption.
        let mut selected = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut unnamed = false;
        for (base, steps) in addresses {
            let root = self.declarations[base];
            assert!(links.contains(&vec![*base]), "missing {root} in {sentence}");
            let mut path = Vec::new();
            let mut first = None;
            for step in steps {
                let Some((key, place)) = self.selected.get(step) else {
                    continue;
                };
                assert!(
                    links.contains(&vec![self.origin(step)]) && links.contains(key),
                    "{sentence}"
                );
                selected.insert((*step, key));
                let (parent, field) = split(place);
                first.get_or_insert(if source.borrowed_base(*step).is_some() {
                    "&"
                } else {
                    parent
                });
                path.push(field);
            }
            let external = self.pointees.contains_key(base);
            let path = path
                .into_iter()
                .map(str::to_string)
                .reduce(|a, b| append(&a, &b))
                .unwrap_or_default();
            names.insert(if path.is_empty() {
                if external {
                    format!("what {root} pointed to on entry")
                } else {
                    root.to_owned()
                }
            } else if external
                && (first != Some(root) || {
                    let (offset, dates) = dates::index(source);
                    dates
                        .patterns
                        .mutable
                        .contains(&(source.bytes(*base).start - offset))
                })
            {
                unnamed = true;
                format!("{path} of what {root} pointed to on entry")
            } else {
                append(root, &path)
            });
        }
        // One address behind a moved input is described by the
        // pointee type. Several addresses owe the distinct paths.
        if unnamed && names.len() == 1 {
            let ty = &self.pointees[&links[0][0]];
            let noun = match ty.as_str() {
                "()" => "unit value",
                "str" => "string slice",
                t => t,
            };
            let (article, given) = what.split_once(' ').unwrap();
            assert!(matches!(article, "a" | "an"));
            assert_eq!(given, noun);
            names = BTreeSet::from([what.to_owned()]);
        }
        for (i, link) in links.iter().enumerate() {
            if let Some((key, _)) = self.selected.get(&link[0]) {
                if self.origin(&link[0]) != link[0] {
                    assert!(
                        selected.contains(&(link[0], key))
                            && links.contains(&vec![self.origin(&link[0])]),
                        "unrelated pattern in {sentence}"
                    );
                    continue;
                }
                assert!(
                    selected.contains(&(link[0], key)) && &links[i + 1] == key,
                    "unrelated selector in {sentence}"
                );
            }
        }
        for option in what.split(", ").flat_map(|s| s.split(" or ")) {
            let option = option.strip_prefix("or ").unwrap_or(option);
            assert!(
                names.remove(option),
                "unrelated address in {sentence}, expected {names:?}"
            );
        }
        assert!(names.is_empty(), "absent {names:?} in {sentence}");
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
                && self
                    .fields
                    .get(from)
                    .is_none_or(|field| overlap(field.name, other.name))
            {
                result.push(key);
            }
        }
        result
    }

    // The caller has already identified the common binding. A
    // conflict on its whole meets every input. Two selections
    // can meet only if one is a prefix of the other.
    pub fn meet(&self, a: Token, b: Token) -> bool {
        match (self.selected.get(&a), self.selected.get(&b)) {
            (Some((_, x)), Some((_, y))) => overlap(split(x).1, split(y).1),
            _ => true,
        }
    }

    // Each operation has a base and an optional selection.
    // When two addresses occur in a conflict their links follow
    // each operand separately, including a reserved receiver.
    pub fn leg(&self, source: &Source<'_>, links: &[Token]) -> Option<(Bytes, String)> {
        let key = source.occurrence(links[0], links.get(1).copied());
        let (field, subject) = self.selected.get(&key)?;
        assert_eq!(links[1], field[0]);
        let (name, suffix) = split(subject);
        let place = append(name, &source.selectors(links[0], field, suffix));
        Some((
            source.bytes(key).start..source.bytes(*field.last().unwrap()).end,
            place,
        ))
    }

    pub fn partial(
        &self,
        source: &Source<'_>,
        name: &str,
        links: &[Vec<Token>],
        sentence: &str,
        exclusive: &BTreeSet<Token>,
    ) -> Vec<Bytes> {
        let mut missing = Vec::new();
        let mut blocked = false;
        for (site, (part, subject)) in &self.selected {
            let original = self.origin(site);
            if !links.contains(&vec![original])
                || (site != &original && !links.contains(part))
                || !(subject.starts_with(&format!("{name}."))
                    || subject.starts_with(&format!("{name} (")))
            {
                continue;
            }
            if moved_on(sentence, subject, source.supplied_on(*site, original)) {
                assert!(links.contains(part));
                missing.push(source.bytes(*site).start..source.bytes(*part.last().unwrap()).end);
            }
            blocked |= exclusive.contains(site)
                && links.contains(part)
                && (sentence.contains(&format!("{subject} is borrowed mutably by "))
                    || sentence.contains(&format!("{subject} is still borrowed mutably through "))
                    || sentence.contains(&format!("{subject} may be borrowed mutably by "))
                    || sentence
                        .contains(&format!("{subject} may still be borrowed mutably through ")));
        }
        assert!(blocked || !missing.is_empty(), "{sentence}");
        missing
    }

    pub fn check_part(
        &self,
        source: &Source<'_>,
        part: &Field<'_>,
        token: Token,
        rest: &[Token],
        sentence: &str,
    ) {
        // A parent and one or more of its parts can all go
        // missing on different arrivals. Read the actual address
        // of each one. A field has a selector even when the next
        // base or that selector has the same spelling.
        let mut unpaid = rest;
        while let Some((site, tail)) = unpaid.split_first() {
            same(&source.token(*site), &source.token(token));
            let at = source.occurrence(*site, tail.first().copied());
            let Some((selected, place)) = self.selected.get(&at) else {
                assert!(
                    moved_on(sentence, self.declarations[&token], site[0]),
                    "{sentence}"
                );
                unpaid = tail;
                continue;
            };
            assert_eq!(self.origin(&at), *site);
            assert_eq!(tail.first(), Some(&selected[0]));
            unpaid = &tail[1..];
            let prior = split(place).1;
            source.selectors(*site, selected, prior);
            assert!(
                part.name == prior || part.name.starts_with(&format!("{prior}.")) ||
                // A child can be absent on one visit and the
                // whole parent absent on a different visit.
                prior.starts_with(&format!("{}.",part.name))
            );
            assert!(
                moved_on(sentence, place, source.supplied_on(at, *site)),
                "{sentence}"
            );
        }
    }
}

fn moved_on(sentence: &str, subject: &str, row: usize) -> bool {
    sentence.split(". ").any(|claim| {
        let Some(after) = claim.strip_prefix(subject) else {
            return false;
        };
        let Some(dates) = after
            .strip_prefix(" moved on L")
            .or_else(|| after.strip_prefix(" may have moved on L"))
        else {
            return false;
        };
        let n = dates.bytes().take_while(u8::is_ascii_digit).count();
        let first = dates[..n].parse::<usize>().unwrap();
        let tail = &dates[n..];
        first == row
            || tail.starts_with(" or earlier") && row < first
            || tail.strip_prefix(" or L").is_some_and(|s| {
                let k = s.bytes().take_while(u8::is_ascii_digit).count();
                s[..k].parse::<usize>().unwrap() == row
            })
    })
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
        if self.implicit(base, chain, suffix) {
            return suffix.to_owned();
        }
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

fn selection(
    source: &Source<'_>,
    evidence: &Details,
    item: &Item,
    receiving: bool,
) -> (Token, Vec<Token>) {
    let keys = &item.pieces;
    assert!(keys.len() >= 2);
    let piece = |at: usize| &evidence.pieces[keys[at] - 1];
    // A declaration of the object behind either operand can
    // follow the two selections. Read the first pair on the left
    // of the supplier, before looking at those extra witnesses.
    // A saved result names the target, the source keyword
    // and then the target selector. Both ends share that order.
    if receiving && keys.len() == 3 && matches!(source.token(piece(1)[0]).as_str(), "if" | "match")
    {
        let [base] = piece(0)[..] else {
            panic!("split target")
        };
        assert!(base < piece(2)[0] && piece(2).last().unwrap() < &piece(1)[0]);
        assert_eq!(
            source.bytes(base).start as u64,
            item.fact["At"][0]
                .as_u64()
                .or_else(|| item.fact["StoreAt"].as_u64())
                .unwrap()
        );
        return (base, piece(2).clone());
    }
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

// Read the old occupants independently of the compiler's list
// of paths with drop glue. Each one must lie inside the written
// field. A one-child parent can have exactly the same glue.
pub(super) fn replacement(base: &str, path: &[String], text: &str) {
    assert!(!path.is_empty());
    let check = |name: &str| {
        let mut words = name.split('.');
        assert_eq!(words.next(), Some(base), "{text}");
        for member in path {
            same(
                words.next().expect("dropped a parent of the written field"),
                member,
            );
        }
    };
    for clause in text.strip_suffix('.').unwrap().split(". ") {
        if let Some(name) = clause.strip_prefix("The String that ") {
            check(name.strip_suffix(" owned is dropped here").unwrap());
        } else if let Some(names) = clause.strip_prefix("Either the old value of ") {
            let (a, b) = names
                .strip_suffix(" is dropped here")
                .unwrap()
                .split_once(" or the old value of ")
                .unwrap();
            check(a);
            check(b);
        } else {
            let names = clause
                .strip_prefix("The old value of ")
                .or_else(|| clause.strip_prefix("The old values of "))
                .expect("missing old value");
            let names = names
                .strip_suffix(" is dropped here")
                .or_else(|| names.strip_suffix(" are dropped here, in that order"))
                .or_else(|| names.strip_suffix(" may be dropped here"))
                .unwrap();
            for name in names.split(", ").flat_map(|p| p.split(" and ")) {
                check(name.strip_prefix("and ").unwrap_or(name));
            }
        }
    }
}

#[test]
fn a_parent_name_cannot_stand_for_a_replaced_child() {
    let written = ["book".into(), "title".into()];
    replacement(
        "b",
        &written,
        "The String that b.book.title owned is dropped here.",
    );
    for claim in [
        "The String that b.book owned is dropped here.",
        "The old value of b.book may be dropped here.",
        "The old values of b.book.title and b.book are dropped here, in that order.",
        "Either the old value of b.book.title or the old value of b.book is dropped here.",
    ] {
        assert!(std::panic::catch_unwind(|| replacement("b", &written, claim)).is_err());
    }
}
