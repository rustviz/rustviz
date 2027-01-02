//! An address can reach its receiver in two dots. Pair them by
//! both occurrences before following the loan from the receiver.
use super::*;

pub(in crate::common::page) struct Pair<'a, 'input> {
    pub sender: Node<'a, 'input>,
    pub receiver: Node<'a, 'input>,
    pub issue: Option<(Token, bool)>,
}

#[derive(Clone, Copy)]
enum Sent {
    Block(bool),
    Assignment,
}

pub(in crate::common::page) fn read<'a, 'input>(
    group: Node<'a, 'input>,
    source: &Source<'_>,
    pointers: &BTreeSet<&str>,
) -> Vec<Pair<'a, 'input>> {
    let mut sent = BTreeMap::new();
    let mut arrivals = BTreeMap::new();
    for dot in group
        .children()
        .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
    {
        let name = dot.attribute("data-rv-label").unwrap();
        let slot = dot.attribute("data-rv-var").unwrap();
        let pointer = pointers.contains(slot);
        // The close of a name can follow either end of a transfer
        // on the same dot. Read the two acts separately, preserving
        // their order and each act's own links.
        let d = caption(dot, source);
        for item in &d.items {
            let text = item.text.as_str();
            if text.ends_with(" is assigned an immutable reference to a constant.") {
                assert!(pointer);
                assert_eq!(
                    text,
                    format!("{name} is assigned an immutable reference to a constant.")
                );
                dates::constant_assignment(source, &d, item);
                continue;
            }
            if text.ends_with(" is assigned an immutable reference to a string literal.") {
                continue;
            }
            let block = text.starts_with(&format!("Rust borrows through {name} for "))
                || text.starts_with(&format!("Rust borrows {name} mutably for "));
            let receipt = text.contains(" gets the mutable reference from L");
            let sending = if block || text.ends_with(" moves out of the block.") {
                Some(Sent::Block(block))
            } else if text.starts_with("This assignment ")
                || pointer
                    && (text == format!("{name} is copied for this assignment.")
                        || text == format!("{name} moves out for this assignment."))
            {
                Some(Sent::Assignment)
            } else if receipt
                || pointer
                    && (text.starts_with(&format!("{name} is assigned "))
                        || text.starts_with("The value from ")
                            && text.ends_with(&format!(" goes into {name}.")))
            {
                None
            } else {
                continue;
            };
            // A call returning an address already supplies its
            // destination on an arrow. Match just this receipt's
            // evidence, even on a dot that also closes a name.
            if sending.is_none() && !receipt {
                let mut returning = group.children().filter(|a| {
                    if a.attribute("data-rv-kind") != Some("arrow")
                        || a.attribute("data-rv-to") != Some(slot)
                        || !a
                            .attribute("data-rv-var")
                            .is_some_and(|id| id.starts_with('f'))
                        || a.attribute("data-rv-line") != dot.attribute("data-rv-line")
                    {
                        return false;
                    }
                    let transfer = caption(*a, source);
                    transfer
                        .pieces
                        .iter()
                        .eq(item.pieces.iter().map(|&i| &d.pieces[i - 1]))
                });
                if let Some(arrow) = returning.next() {
                    assert!(returning.next().is_none());
                    assert!(visits(arrow).eq(visits(dot)));
                    assert_eq!(arrow.attribute("data-tooltip-text"), Some(text));
                    continue;
                }
            }
            assert!(
                item.fact["Event"].is_number()
                    || item.fact["At"].is_array()
                    || item.fact["StoreAt"].is_number()
            );
            let links = dates::links(source, &d, item);
            assert!(item.pieces.iter().all(|&i| d.pieces[i - 1].len() == 1));
            let row = number(dot, "data-rv-line");
            let key = if receipt || matches!(sending, Some(Sent::Block(_))) {
                let &[start, end, brace] = links.as_slice() else {
                    panic!("incomplete transfer across a close")
                };
                assert_eq!(source.token(brace), "}");
                assert!(end < start && start < brace);
                assert_eq!(row, if receipt { brace[0] } else { start[0] });
                (start, end, Some(brace))
            } else {
                let &[start, end] = links.as_slice() else {
                    panic!("incomplete assignment")
                };
                assert!(end < start);
                let finish = dates::assignment_end(source, end);
                assert!(start[0] < finish);
                assert_eq!(row, if sending.is_some() { start[0] } else { finish });
                (start, end, None)
            };
            let act = (dot, item.text.clone(), item.fact["Event"].as_u64());
            if let Some(kind) = sending {
                assert!(sent.insert(key, (act, kind)).is_none());
            } else {
                assert!(arrivals.insert(key, act).is_none());
            }
        }
    }

    let mut pairs = Vec::new();
    for (key, ((sender, before, i), kind)) in sent {
        let (receiver, after, j) = arrivals.remove(&key).expect("lost pointer receipt");
        let height = |dot: Node<'_, '_>| number(dot.first_element_child().unwrap(), "cy");
        if height(sender) == height(receiver) {
            // A close and both contacts can fit on one track.
            // Recover their order from the operand, the brace
            // and the two distinct history entries on this row.
            let brace = key.2.expect("two rows of an assignment at one height");
            assert_eq!(key.0[0], brace[0]);
            assert_ne!(
                sender.attribute("data-rv-var"),
                receiver.attribute("data-rv-var")
            );
            assert!(i.unwrap() < j.unwrap());
        } else {
            assert!(height(sender) < height(receiver));
        }
        let from = sender.attribute("data-rv-var").unwrap();
        let to = receiver.attribute("data-rv-var").unwrap();
        let x = sender.attribute("data-rv-label").unwrap();
        let y = receiver.attribute("data-rv-label").unwrap();
        assert!(pointers.contains(to));
        // The receiver can go out of scope while the loan of
        // the caller's value persists. A move has no such promise.
        let before = if let Some(action) =
            before.strip_suffix(" This borrow stays active through the return.")
        {
            assert!(pointers.contains(from));
            assert!(matches!(kind, Sent::Block(true)) || action.starts_with("This assignment "));
            let ty = dates::result_type(source, key.0);
            let mut result = syn::parse_str::<syn::Type>(&source.text[ty]).unwrap();
            while let syn::Type::Paren(p) = result {
                result = *p.elem;
            }
            assert!(matches!(result, syn::Type::Reference(_)));
            action
        } else {
            before.as_str()
        };
        let issue = match kind {
            Sent::Block(loan) => {
                let heading = group
                    .children()
                    .find(|node| {
                        node.attribute("data-rv-kind") == Some("header")
                            && node.attribute("data-rv-var") == Some(to)
                    })
                    .unwrap();
                let title = caption(heading, source);
                assert_eq!(title.pieces[0], [key.1]);
                assert!(title.items[0].text.starts_with(&format!("{y}: &mut ")));
                let expected = if !loan {
                    assert!(pointers.contains(from));
                    format!("{x} moves out of the block.")
                } else if pointers.contains(from) {
                    format!("Rust borrows through {x} for {y}.")
                } else {
                    format!("Rust borrows {x} mutably for {y}.")
                };
                assert_eq!(before, expected);
                assert_eq!(
                    after,
                    format!("{y} gets the mutable reference from L{}.", key.0[0])
                );
                loan.then_some((key.0, true))
            }
            Sent::Assignment if before.starts_with("This assignment ") => {
                let action = |how| {
                    if pointers.contains(from) {
                        format!("This assignment {how} reborrows what {x} points to.")
                    } else {
                        format!("This assignment borrows {x} {how}.")
                    }
                };
                let exclusive = before == action("mutably");
                assert!(exclusive || before == action("immutably"));
                assert!(
                    after.starts_with(&format!("{y} is assigned an immutable reference to "))
                        || exclusive
                            && after
                                .starts_with(&format!("{y} is assigned a mutable reference to "))
                );
                Some((key.0, exclusive))
            }
            Sent::Assignment => {
                assert!(pointers.contains(from));
                assert_eq!(after, format!("The value from {x} goes into {y}."));
                None
            }
        };
        pairs.push(Pair {
            sender,
            receiver,
            issue,
        });
    }
    assert!(arrivals.is_empty(), "receipt without a transfer");
    pairs
}
