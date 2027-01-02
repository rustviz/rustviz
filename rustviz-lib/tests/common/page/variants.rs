//! A private tag refines the meaning of a notch without
//! inventing another written arm.
pub(super) fn disposal(owner: &str, clause: &str, possible: bool) {
    let body = if possible {
        clause.strip_suffix(" may be dropped here.").unwrap()
    } else {
        clause
            .strip_prefix("Rust ")
            .unwrap()
            .strip_suffix(" here.")
            .unwrap()
    };
    let lists = body
        .split(", ")
        .flat_map(|s| s.split(" or "))
        .collect::<Vec<_>>();
    let repeated = lists.len() > 1 && body.contains(" and then ");
    let count = lists.len();
    let mut seen = std::collections::BTreeSet::new();
    for (i, mut row) in lists.into_iter().enumerate() {
        if count > 2 && i + 1 == count {
            row = row.strip_prefix("or ").unwrap();
        }
        if possible {
            if i == 0 && count == 2 {
                row = row.strip_prefix("Either ").unwrap();
            }
            if repeated && i + 1 < count {
                row = row.strip_suffix(" may be dropped here").unwrap();
            }
        } else {
            if i == 0 && count == 2 && repeated {
                row = row.strip_prefix("either ").unwrap();
            }
            if i == 0 || repeated {
                row = row.strip_prefix("drops ").unwrap();
            }
            if i == 0 && count == 2 && !repeated {
                row = row.strip_prefix("either ").unwrap();
            }
        }
        assert!(seen.insert(row));
        let article = if possible && i == 0 && count != 2 {
            "The"
        } else {
            "the"
        };
        if row == format!("{article} whole value of {owner}") {
            continue;
        }
        for name in row.split(" and then ") {
            let piece = name
                .strip_prefix(owner)
                .unwrap()
                .strip_prefix(" (")
                .unwrap();
            let (variant, rest) = piece.split_once(')').unwrap();
            assert!(!variant.is_empty() && !variant.contains(' '));
            assert!(rest.is_empty() || rest.starts_with('.'));
        }
    }
}
