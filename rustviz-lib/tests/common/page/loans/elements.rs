//! A single element of Vec<&T> supplies the inner reference. Recover
//! both ends of its transfer from the public occurrence links.
//! The input loan of the list itself does not travel with it.
use super::*;

impl<'a> Results<'a> {
    pub(in super::super) fn element_copies(
        &mut self,
        group: Node<'a, '_>,
        source: &Source<'_>,
        types: &BTreeMap<&str, String>,
    ) {
        for arrow in group.children().filter(|m| {
            m.attribute("data-rv-kind") == Some("arrow")
                && matches!(m.attribute("data-rv-event"), Some("copy" | "slice"))
        }) {
            let call = arrow.attribute("data-rv-var").unwrap();
            let label = arrow.attribute("data-rv-label").unwrap();
            if !call.starts_with('f') || !label.ends_with(']') {
                continue;
            }
            let d = caption(arrow, source);
            let key = &d.pieces[0];
            if !source.token(key[0]).starts_with('[') {
                continue;
            }
            // A bare subscript at the top of a printed argument is
            // borrowed by the expansion, even when its item is Copy.
            if dates::printing::borrowed(source, key[0]) {
                continue;
            }
            let owner = indexed(source, label, key);
            let mut inputs = group.children().filter(|m| {
                m.attribute("data-rv-kind") == Some("arrow")
                    && m.attribute("data-rv-to") == Some(call)
                    && m.attribute("data-rv-label") == Some(owner)
                    && matches!(m.attribute("data-rv-event"), Some("borrow" | "copy"))
                    && caption(*m, source).pieces.get(1) == Some(key)
            });
            let incoming = inputs.next().expect("missing indexed list");
            assert!(inputs.next().is_none());
            let ty = &types[incoming.attribute("data-rv-var").unwrap()];
            let base = ty
                .strip_prefix("&mut ")
                .or_else(|| ty.strip_prefix('&'))
                .unwrap_or(ty);
            if dates::range_key(source, key[0]) {
                // Leave the transfer to the ordinary call checker.
                // For a named destination its type can also be read.
                if let Some(item) = base
                    .strip_prefix("Vec<")
                    .and_then(|t| t.strip_suffix('>'))
                    .or_else(|| base.strip_prefix('[').and_then(|t| t.strip_suffix(']')))
                {
                    if let Some(dest) = types.get(arrow.attribute("data-rv-to").unwrap()) {
                        if dest.starts_with('&') {
                            assert_eq!(dest, &format!("&[{item}]"));
                        }
                    }
                }
                continue;
            }
            let Some(item) = base
                .strip_prefix("Vec<")
                .and_then(|t| t.strip_suffix('>'))
                .filter(|s| s.starts_with('&'))
            else {
                continue;
            };
            let to = arrow.attribute("data-rv-to").unwrap();
            let name = arrow.attribute("data-rv-to-label").unwrap();
            if types
                .get(to)
                .is_some_and(|dest| *dest == format!("&{item}"))
            {
                continue;
            }
            assert!(visits(incoming).eq(visits(arrow)));
            let list = caption(incoming, source);
            let receiver = &list.pieces[0];
            let text = &d.items[0].text;
            let slice = arrow.attribute("data-rv-event") == Some("slice");
            if slice {
                assert_eq!(item, "&String");
            }
            let what = if slice {
                "a string slice"
            } else {
                "an immutable reference"
            };
            let field = !to.starts_with('f')
                && to != "caller"
                && types.get(to).is_none_or(|ty| !ty.starts_with('&'));
            let sign = if field {
                assert_eq!(d.pieces.get(1), Some(receiver));
                let words = if slice {
                    "A string slice"
                } else {
                    "An immutable reference"
                };
                assert!(
                    text.starts_with(&format!("{words} from {label} goes into ")),
                    "{text}"
                );
                format!("{label} supplies {what} from {owner}.")
            } else {
                assert_eq!(d.pieces.last(), Some(receiver));
                let expected = if to == "caller" {
                    assert_eq!(d.pieces.len(), 2);
                    format!("The caller receives {what} from {label}.")
                } else {
                    assert_eq!(d.pieces.len(), 3);
                    if incoming.attribute("data-rv-event") == Some("borrow") {
                        assert_eq!(list.pieces.get(2), d.pieces.get(1));
                    } else {
                        assert!(ty.starts_with('&') && list.pieces.len() == 2);
                    }
                    let target = &d.pieces[1];
                    if to.starts_with('f') {
                        if slice {
                            format!("A string slice from {label} is passed to {name}.")
                        } else {
                            format!("{label} passes an immutable reference from {owner} to {name}.")
                        }
                    } else {
                        let dest = &types[to];
                        assert_eq!(dest, if slice { "&str" } else { item });
                        let direct = dates::index_initializer(
                            source,
                            target[0],
                            receiver[0],
                            *key.last().unwrap(),
                        );
                        if direct && !slice {
                            assert!(group.children().any(|m| {
                                m.attribute("data-rv-kind") == Some("header")
                                    && m.attribute("data-rv-var") == Some(to)
                                    && caption(m, source).pieces.first() == Some(target)
                            }));
                            format!("{label} copies a reference out of {owner} into {name}.")
                        } else {
                            format!("{name} receives {what} from {label}.")
                        }
                    }
                };
                assert_eq!(text, &expected);
                expected
            };
            assert!(
                group.children().any(|m| {
                    m.attribute("data-rv-kind") == Some("fn")
                        && m.attribute("data-rv-var") == Some(call)
                        && m.attribute("data-tooltip-text") == Some(sign.as_str())
                        && if field {
                            caption(m, source).pieces.first() == Some(key)
                        } else {
                            caption(m, source).pieces == d.pieces
                        }
                }),
                "missing sign for {sign}"
            );
            assert!(self.elements.insert(call, (key[0], owner)).is_none());
        }
    }
}
